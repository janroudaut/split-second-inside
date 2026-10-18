//! Aim point and destination speed of a driver on the AI track. **[inf]**: the exe builds them from a 20-entry predicted-path table
//! (`0x520f20`, `0x5214d0`, `0x521b10`, `0x520590`, docs/30 section 6) whose lane geometry lives in the undecoded `.lip` link words;
//! this is a pure-pursuit stand-in feeding the transcribed control chain. The skill speed factor is applied to the destination speed.

use crate::control::DriveTarget;

#[derive(Debug, Clone)]
pub struct Line {
    pub pts: Vec<[f32; 2]>,
    /// Distance of each point along the closed line.
    pub cum: Vec<f32>,
    pub length: f32,
}

fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

impl Line {
    pub fn new(pts: Vec<[f32; 2]>) -> Line {
        let mut cum = Vec::with_capacity(pts.len());
        let mut s = 0.0;
        for i in 0..pts.len() {
            cum.push(s);
            s += dist(pts[i], pts[(i + 1) % pts.len()]);
        }
        Line { pts, cum, length: s }
    }

    /// Closed Catmull-Rom curve through `nodes`, resampled about every `step` metres.
    pub fn smooth(nodes: &[[f32; 2]], step: f32) -> Line {
        let n = nodes.len();
        let mut pts = Vec::new();
        for i in 0..n {
            let (p0, p1, p2, p3) = (nodes[(i + n - 1) % n], nodes[i], nodes[(i + 1) % n], nodes[(i + 2) % n]);
            let m = (dist(p1, p2) / step).ceil().max(1.0) as usize;
            for k in 0..m {
                let t = k as f32 / m as f32;
                let c = |a: f32, b: f32, c: f32, d: f32| 0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t);
                pts.push([c(p0[0], p1[0], p2[0], p3[0]), c(p0[1], p1[1], p2[1], p3[1])]);
            }
        }
        Line::new(pts)
    }

    /// Index of the point nearest to `p`, searched within `window` points of `hint` when given.
    pub fn nearest(&self, p: [f32; 2], hint: Option<(usize, usize)>) -> usize {
        let n = self.pts.len();
        let range: Box<dyn Iterator<Item = usize>> = match hint {
            Some((h, w)) => Box::new((0..=2 * w).map(move |k| (h + n + k - w) % n)),
            None => Box::new(0..n),
        };
        range.min_by(|&a, &b| dist(self.pts[a], p).total_cmp(&dist(self.pts[b], p))).unwrap_or(0)
    }

    /// Point at distance `s` along the line (wrapping).
    pub fn at(&self, s: f32) -> [f32; 2] {
        let s = s.rem_euclid(self.length);
        let i = self.cum.partition_point(|&c| c <= s).saturating_sub(1);
        let (a, b) = (self.pts[i], self.pts[(i + 1) % self.pts.len()]);
        let seg = dist(a, b).max(1e-6);
        let t = ((s - self.cum[i]) / seg).clamp(0.0, 1.0);
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
    }

    /// Speed allowed at `s` by the bends within `horizon` metres ahead: the cornering speed of each bend, raised by the braking
    /// distance to it.
    pub fn allowed_speed(&self, s: f32, p: &Params) -> f32 {
        let step = p.sample;
        let mut best = p.max_speed;
        let mut k = 0.0;
        while k <= p.horizon {
            let (a, b, c) = (self.at(s + k), self.at(s + k + step), self.at(s + k + 2.0 * step));
            let h1 = (b[1] - a[1]).atan2(b[0] - a[0]);
            let h2 = (c[1] - b[1]).atan2(c[0] - b[0]);
            let turn = (h2 - h1 + std::f32::consts::PI).rem_euclid(2.0 * std::f32::consts::PI) - std::f32::consts::PI;
            let curvature = turn.abs() / step;
            let corner = if curvature > 1e-4 { (p.lateral_accel / curvature).sqrt() } else { p.max_speed };
            best = best.min((corner * corner + 2.0 * p.brake_decel * k).sqrt());
            k += step;
        }
        best
    }
}

/// Calibration knobs, in metres and m/s (the destination speed leaves in the driver's speed unit through `speed_unit`).
#[derive(Debug, Clone, Copy)]
pub struct Params {
    pub look_min: f32,
    pub look_per_speed: f32,
    pub lateral_accel: f32,
    pub brake_decel: f32,
    pub max_speed: f32,
    pub horizon: f32,
    pub sample: f32,
}

impl Default for Params {
    fn default() -> Self {
        Params { look_min: 12.0, look_per_speed: 0.45, lateral_accel: 7.0, brake_decel: 14.0, max_speed: 90.0, horizon: 200.0, sample: 8.0 }
    }
}

#[derive(Debug, Clone)]
pub struct Follower {
    pub params: Params,
    hint: Option<usize>,
    /// Distance along the line of the nearest point.
    pub progress: f32,
}

impl Default for Follower {
    fn default() -> Self {
        Follower { params: Params::default(), hint: None, progress: 0.0 }
    }
}

impl Follower {
    /// Target for a car at `pos` moving at `speed_mps`; `speed_factor` is the skill curve value and `speed_unit` converts m/s to the
    /// speed unit of the controls.
    pub fn target(&mut self, line: &Line, pos: [f32; 2], speed_mps: f32, speed_factor: f32, speed_unit: f32) -> DriveTarget {
        let i = line.nearest(pos, self.hint.map(|h| (h, 60)));
        self.hint = Some(i);
        self.progress = line.cum[i];
        let p = &self.params;
        let look = p.look_min + p.look_per_speed * speed_mps;
        DriveTarget {
            pos: line.at(self.progress + look),
            dest_speed: line.allowed_speed(self.progress, p) * speed_factor * speed_unit,
            controls_override: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn circle(r: f32, n: usize) -> Line {
        Line::new((0..n).map(|k| {
            let a = k as f32 / n as f32 * std::f32::consts::TAU;
            [r * a.cos(), r * a.sin()]
        }).collect())
    }

    #[test]
    fn the_smooth_curve_passes_through_the_nodes_and_keeps_the_length_of_a_circle() {
        let c = circle(100.0, 24);
        let l = Line::smooth(&c.pts, 3.0);
        assert!(l.pts.len() > 200 && c.pts.iter().all(|p| l.pts.iter().any(|q| dist(*p, *q) < 1e-3)));
        assert!((l.length - std::f32::consts::TAU * 100.0).abs() < 2.0, "{}", l.length);
    }

    #[test]
    fn corner_speed_is_sqrt_of_lateral_acceleration_times_radius() {
        let l = circle(100.0, 200);
        let p = Params::default();
        let v = l.allowed_speed(0.0, &p);
        let expect = (p.lateral_accel * 100.0).sqrt();
        assert!((v - expect).abs() < 0.03 * expect, "{v} vs {expect}");
    }

    #[test]
    fn a_straight_before_a_bend_allows_more_than_the_bend_by_the_braking_distance() {
        let mut pts: Vec<[f32; 2]> = (0..40).map(|k| [k as f32 * 10.0, 0.0]).collect();
        pts.extend((0..40).map(|k| {
            let a = k as f32 / 40.0 * std::f32::consts::PI;
            [400.0 + 30.0 * a.sin(), 30.0 - 30.0 * a.cos()]
        }));
        pts.extend((1..40).map(|k| [400.0 - k as f32 * 10.0, 60.0]));
        pts.extend((1..6).map(|k| [0.0, 60.0 - k as f32 * 10.0]));
        let l = Line::new(pts);
        let p = Params::default();
        assert!(l.allowed_speed(0.0, &p) > l.allowed_speed(380.0, &p));
    }

    #[test]
    fn the_target_is_ahead_on_the_line_and_the_nearest_point_is_tracked() {
        let l = circle(100.0, 200);
        let mut f = Follower::default();
        let t = f.target(&l, [100.0, 0.5], 20.0, 1.0, 1.0);
        assert!(t.pos[1] > 10.0 && (t.pos[0] - 100.0).abs() < 10.0, "{:?}", t.pos);
        assert!(f.progress < 5.0);
    }
}
