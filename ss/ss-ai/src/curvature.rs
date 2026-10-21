//! The curvature of the lane ahead of a point and the speed an AI car is put back with (docs/51 section 6.19), replayed against the executable on real tracks
//! (`tools/ai/golden_curvature.py`, `ss-sandbox/tests/curvature.rs`).
//!
//! * `0xa1c090` builds the centre line of a link as a cubic Hermite curve in (x, z): the start and end node positions and, as tangents, half the difference of the neighbouring
//!   nodes (`0xa1d680`, `0xa1d6a0`: the first link into the start node and the first link out of the end node); `0xa1c650` is its derivative.
//! * `0xa1c780` walks a distance along the chord length of the links, taking at a fork the successor whose tangent turns least.
//! * `0x49ca80` (through `0x439210`) takes the tangents at the point and at 10, 50 and 100 m ahead (`Point n: Distance`) and sums the angles between them weighted by
//!   `Point n: Weight`.
#![allow(clippy::manual_clamp)]

use crate::curve::Curve;
use crate::lane::Lane;

/// `Logic/Respot/TrackCurvature` of `racesetupstatic.params`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Curvature {
    pub dist: [f32; 3],
    pub weight: [f32; 3],
}

impl Default for Curvature {
    fn default() -> Self {
        Curvature { dist: [10.0, 50.0, 100.0], weight: [0.5, 0.3, 0.2] }
    }
}

/// `0xd752c8`, `0xd752cc`: the tangent of a link whose centre line has no neighbouring node on one side.
const NO_SPLINE: [f32; 2] = [f32::from_bits(0x1413_1313), f32::from_bits(0x1314_1313)];
/// `0xba1648`: two tangents closer than this (squared distance) count as the same direction.
const SAME_DIRECTION: f32 = 0.001;

fn unit2(v: [f32; 2]) -> [f32; 2] {
    let n = (v[1] * v[1] + v[0] * v[0]).sqrt();
    let inv = if n == 0.0 { 0.0 } else { 1.0 / n };
    [v[0] * inv, v[1] * inv]
}

fn turn(a: [f32; 2], b: [f32; 2]) -> f32 {
    let dot = a[1] * b[1] + a[0] * b[0];
    f64::from(dot.max(-1.0).min(1.0)).acos() as f32
}

/// [`turn`], 0 for two tangents closer than [`SAME_DIRECTION`].
fn angle(a: [f32; 2], b: [f32; 2]) -> f32 {
    let (dx, dz) = (a[0] - b[0], a[1] - b[1]);
    if dz * dz + dx * dx < SAME_DIRECTION {
        0.0
    } else {
        turn(a, b)
    }
}

impl Lane {
    /// `0xa1c090`: `[p0, p1, m0, m1]` in (x, z) of the link's centre line, `None` without a node before the start or after the end.
    fn centre_line(&self, link: usize) -> Option<[[f32; 2]; 4]> {
        let l = &self.links[link];
        let (s, e) = (&self.nodes[l.start], &self.nodes[l.end]);
        let prev = &self.nodes[self.links[s.first_in?].start];
        let next = &self.nodes[self.links[e.first_out?].end];
        let half = |a: f32, b: f32| (a - b) * 0.5;
        Some([[s.pos[0], s.pos[2]], [e.pos[0], e.pos[2]], [half(e.pos[0], prev.pos[0]), half(e.pos[2], prev.pos[2])], [half(next.pos[0], s.pos[0]), half(next.pos[2], s.pos[2])]])
    }

    /// `0xa1c650`: the derivative of the centre line at fraction `t`, in (x, z).
    pub fn tangent(&self, link: usize, t: f32) -> [f32; 2] {
        let Some([p0, p1, m0, m1]) = self.centre_line(link) else { return NO_SPLINE };
        let t2 = t * t;
        let h11 = t2 * 3.0 - t * 2.0;
        let h10 = t2 * 3.0 - t * 4.0 + 1.0;
        let six_t = t * 6.0;
        let h00 = t2 * 6.0 - six_t;
        let h01 = t2 * -6.0 + six_t;
        let x = ((p0[0] * h00 + p1[0] * h01) + m0[0] * h10) + m1[0] * h11;
        let z = ((p0[1] * h00 + p1[1] * h01) + m0[1] * h10) + m1[1] * h11;
        [x, z]
    }

    fn chord(&self, link: usize) -> f32 {
        let l = &self.links[link];
        let (a, b) = (self.nodes[l.start].pos, self.nodes[l.end].pos);
        let (dx, dy, dz) = (b[0] - a[0], b[1] - a[1], b[2] - a[2]);
        ((dz * dz + dy * dy) + dx * dx).sqrt()
    }

    /// `0xa1c780(link, frac, distance)` (`walk_on`): the link and fraction `distance` metres of chord length on from `frac` of `link`; at a fork the successor whose tangent at the
    /// arrival differs least from the tangent at the start. `None` at a link without successors (the executable returns null there).
    pub fn walk_on(&self, link: usize, frac: f32, distance: f32) -> Option<(usize, f32)> {
        let len = self.chord(link);
        let rest = (1.0 - frac) * len;
        let end = distance / len + frac;
        if 1.0 >= end {
            return Some((link, end));
        }
        let start = unit2(self.tangent(link, frac));
        let left = distance - rest;
        let mut best: Option<(f32, usize, f32)> = None;
        for &n in &self.links[link].next {
            let (l, f) = self.walk_on(n, 0.0, left)?;
            if self.links[l].next.is_empty() {
                return None;
            }
            let a = turn(start, unit2(self.tangent(l, f)));
            if best.is_none_or(|b| b.0 > a) {
                best = Some((a, l, f));
            }
        }
        best.map(|b| (b.1, b.2))
    }

    /// `0x49ca80`: the weighted sum of the angles between the tangents at `frac` of `link` and 10, 50 and 100 m on. `None` when the lane ends.
    pub fn curvature(&self, link: usize, frac: f32, c: &Curvature) -> Option<f32> {
        let mut at = (link, frac);
        let mut u = [unit2(self.tangent(link, frac)); 4];
        let mut done = 0.0;
        for k in 0..3 {
            at = self.walk_on(at.0, at.1, c.dist[k] - done)?;
            done = c.dist[k];
            u[k + 1] = unit2(self.tangent(at.0, at.1));
        }
        let a = [angle(u[0], u[1]), angle(u[1], u[2]), angle(u[2], u[3])];
        Some((a[0] * c.weight[0] + a[1] * c.weight[1]) + a[2] * c.weight[2])
    }
}

/// `0xa1d460`: the fraction of the projection of `p` on the segment `a`-`b` (not clamped).
pub fn projection(a: [f32; 3], b: [f32; 3], p: [f32; 3]) -> f32 {
    let (dx, dy, dz) = (b[0] - a[0], b[1] - a[1], b[2] - a[2]);
    let len2 = (dx * dx + dz * dz) + dy * dy;
    let dot = (dx * (a[0] - p[0]) + dz * (a[2] - p[2])) + dy * (a[1] - p[1]);
    (-1.0 / len2) * dot
}

/// `0x439400` without the human branch: the speed in metres per second an AI car is put back with at `point` on `link`.
pub struct AiSpeed<'a> {
    pub curvature: Curvature,
    /// `CurvatureVsSpeed` at `0xd6b070`: the curvature (0 to 1) to the speed the lane allows.
    pub curve: &'a Curve,
    /// `*[veh+0x830]`, `HighSpeedEffects/mHighSpeedMPH` of the car.
    pub top_mph: f32,
}

/// `0xba7b7c`, the executable's mile per hour.
const MPH: f32 = f32::from_bits(0x3ee4_d5e7);

impl AiSpeed<'_> {
    /// The start node's `Respot Speed Overwrite` above 1 mph, as for a human; else the speed of the node's extra word 1 when above 0 (the node 0 excepted: `0x439511` tests its record's index), else the car's top speed, then the smaller of
    /// that and what the curvature of the lane at the point allows. The rule that matches the car to a human racer within `Velocity/Distance between player and AI to respot
    /// at maximum speed` (`0x439482`) is not ported **[?]**: it reads fields of the vehicle input that nothing here sets.
    pub fn speed(&self, lane: &Lane, link: usize, point: [f32; 3]) -> f32 {
        let l = &lane.links[link];
        let node = &lane.nodes[l.start];
        if node.respot_speed > 1.0 {
            return node.respot_speed * MPH;
        }
        let base = if l.start != 0 && node.ai_respot_mph > 0.0 { node.ai_respot_mph * MPH } else { self.top_mph * MPH };
        let t = projection(node.pos, lane.nodes[l.end].pos, point);
        let Some(c) = lane.curvature(link, t, &self.curvature) else { return base };
        let allowed = self.curve.eval(c.max(0.0).min(1.0));
        if 0.0 > base { 0.0 } else if base > allowed { allowed } else { base }
    }
}
