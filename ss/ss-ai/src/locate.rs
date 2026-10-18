//! Car locator of the AI route planner (`DrivingAI::cRoutePlanner` update, SSAI override `0x52dd90`): which link of the lane a world point belongs to.
//!
//! * `Lane::search` is `0xa1aab0`: candidates are the links whose box overlaps the cube of half-size `radius` around the point (the box tree's
//!   collector `0xa1a760` tests node boxes with `0x577700`; leaves are the link boxes), kept when the section test agrees with `flag`
//!   (section extra word 0 >= 0.01), ranked by the 3D distance from the point to the link's bilinear patch evaluated at the point's own lateral
//!   and along coordinates; links within `vgap` metres vertically form the "near" class, the others the "far" class.
//! * `Lane::nearest` is `0xa1a1a0` (every link, early exit under 1e-6) on the metric `Lane::dist2` (`0xa1cd30`).
//!
//! * `Lane::seed` is `0xa1ac70` (hypotheses of a first fix): links whose box contains the point in x and z and whose quad contains it
//!   (`Lane::quad_contains`, `0xa1be20`: even-odd crossing count of a ray toward +x).
//!
//! The base-class update `0xa47f10` with its search `0xa1a860` is not used: the only vtable that holds it is the base class's own, and both
//! derived planners (racers and Nemesis trucks) override the update with `0x52dd90`.
//! Candidate order is the link index order (the exe's is the tree traversal order, which only matters on exact distance ties) **[inf]**.
#![allow(clippy::manual_clamp)]

use crate::lane::{Lane, Position};

impl Lane {
    /// Squared distance of `p` to `link` as `0xa1cd30` measures it: 0 inside the quad, the squared centre-line offset when only the lateral
    /// coordinate is out, the squared distance to the nearer end node when the along coordinate is out.
    pub fn dist2(&self, link: usize, p: [f32; 3]) -> f32 {
        let l = &self.links[link];
        let a = self.along(link, p);
        if a < 0.0 || 1.0 < a {
            let n = &self.nodes[if 0.0 > a { l.start } else { l.end }];
            let (vx, vy, vz) = (p[0] - n.pos[0], p[1] - n.pos[1], p[2] - n.pos[2]);
            return (vy * vy + vx * vx) + vz * vz;
        }
        let lat = self.lateral(link, p);
        if lat >= 0.0 && 1.0 >= lat {
            return 0.0;
        }
        let (ws, we) = (self.nodes[l.start].width, self.nodes[l.end].width);
        let w = (we - ws) * a + ws;
        let v = w * (0.5 - lat);
        v * v
    }

    /// `0xa1a1a0`: the link nearest to `p` over the whole lane and its `dist2`; `None` only for a lane without links.
    pub fn nearest(&self, p: [f32; 3]) -> (Option<usize>, f32) {
        let mut best = f32::from_bits(0x7f7f_ffff);
        let mut found = None;
        for i in 0..self.links.len() {
            let d = self.dist2(i, p);
            if found.is_none() || best > d {
                best = d;
                found = Some(i);
                if 1.0e-6 > d.abs() {
                    break;
                }
            }
        }
        (found, best)
    }

    /// `0xa1aab0`: `(near, far)` links of the point.
    pub fn search(&self, p: [f32; 3], radius: f32, vgap: f32, flag: bool) -> (Option<usize>, Option<usize>) {
        let lo = [p[0] - radius, p[1] - radius, p[2] - radius];
        let hi = [p[0] + radius, p[1] + radius, p[2] + radius];
        let max = f32::from_bits(0x7f7f_ffff);
        let (mut best1, mut best2) = (max, max);
        let (mut near, mut far) = (None, None);
        for (i, l) in self.links.iter().enumerate() {
            let overlap = (0..3).all(|k| l.bbox[0][k] < hi[k] && lo[k] <= l.bbox[1][k]);
            if !overlap || (f32::from_bits(self.sections[l.section].extra[0]) >= 0.01) != flag {
                continue;
            }
            let (lat, along) = (self.lateral(i, p), self.along(i, p));
            let w = self.world(&crate::lane::Position { link: i, lateral: lat, along });
            let (dy, dz, dx) = (w[1] - p[1], w[2] - p[2], w[0] - p[0]);
            let d2 = (dz * dz + dy * dy) + dx * dx;
            let ady = if 0.0 > dy { -0.0 - dy } else { dy };
            if vgap > ady {
                if best1 > d2 {
                    best1 = d2;
                    near = Some(i);
                }
            } else if best2 > d2 {
                best2 = d2;
                far = Some(i);
            }
        }
        (near, far)
    }

    /// `0xa1be20`: the point lies inside the quad of the link (corners: start left, start right, end right, end left), ray toward +x.
    pub fn quad_contains(&self, link: usize, p: [f32; 3]) -> bool {
        let l = &self.links[link];
        let (a, b) = (&self.nodes[l.start], &self.nodes[l.end]);
        let c = [a.edge(-0.5), a.edge(0.5), b.edge(0.5), b.edge(-0.5)];
        let (px, pz) = (p[0], p[2]);
        let mut count = 0u32;
        for k in 0..4 {
            let (a, b) = (c[k], c[(k + 1) & 3]);
            let zmin = if a[2] > b[2] { b[2] } else { a[2] };
            if !(pz > zmin) {
                continue;
            }
            let zmax = if b[2] > a[2] { b[2] } else { a[2] };
            if zmax < pz {
                continue;
            }
            let xmax = if b[0] > a[0] { b[0] } else { a[0] };
            if xmax < px {
                continue;
            }
            if a[2] == b[2] {
                continue;
            }
            if a[0] == b[0] {
                count += 1;
                continue;
            }
            let x = ((pz - a[2]) * (b[0] - a[0])) / (b[2] - a[2]) + a[0];
            if !(x < px) {
                count += 1;
            }
        }
        count & 1 == 1
    }

    /// `0xa1ac70` with the quad filter on: the links whose box contains `(x, z)` and whose quad contains `p`, in link index order **[inf]**.
    pub fn seed(&self, p: [f32; 3]) -> Vec<usize> {
        (0..self.links.len())
            .filter(|&i| {
                let b = &self.links[i].bbox;
                !(b[0][0] > p[0] || p[0] > b[1][0] || b[0][2] > p[2] || p[2] > b[1][2]) && self.quad_contains(i, p)
            })
            .collect()
    }

    /// `0xa1ce10`: how far `p` lies from the link: 0 inside the quad, otherwise the squared length of the excess along the link plus the squared
    /// width-scaled excess across it.
    pub fn metric(&self, link: usize, p: [f32; 3]) -> f32 {
        let l = &self.links[link];
        let (a, lat) = (self.along(link, p), self.lateral(link, p));
        if !(a < 0.0 || 1.0 < a || lat < 0.0 || !(1.0 >= lat)) {
            return 0.0;
        }
        let (mut d, ac);
        if a > 1.0 {
            let v = (a - 1.0) * self.length_at(link, 0.5);
            d = v * v;
            ac = 1.0;
        } else if 0.0 > a {
            let v = a.abs() * self.length_at(link, 0.5);
            d = v * v;
            ac = 0.0;
        } else {
            d = 0.0;
            ac = a;
        }
        let (we, ws) = (self.nodes[l.end].width, self.nodes[l.start].width);
        if lat > 1.0 {
            let w = ((we - ws) * ac + ws) * (lat - 1.0);
            d = w * w + d;
        } else if 0.0 > lat {
            let w = ((we - ws) * ac + ws) * lat.abs();
            d = w * w + d;
        }
        d
    }

    /// `0xa1a860` called as the obstacle code calls it (no section filter, no global fallback): among the links whose box holds `p` and whose quad
    /// contains it, the one whose centre line passes nearest when `p` is inside the link's coordinates, else the one nearest the middle of its quad.
    /// Candidate order is the link index order **[inf]**.
    pub fn locate_point(&self, p: [f32; 3]) -> Option<usize> {
        let max = f32::from_bits(0x7f7f_ffff);
        let (mut d_in, mut l_in, mut d_out, mut l_out) = (max, None, max, None);
        for (i, l) in self.links.iter().enumerate() {
            let b = &l.bbox;
            if !(0..3).all(|k| !(b[0][k] > p[k]) && !(p[k] > b[1][k])) || !self.quad_contains(i, p) {
                continue;
            }
            let (lat, along) = (self.lateral(i, p), self.along(i, p));
            if lat > 0.0 && 1.0 > lat && along > 0.0 && 1.0 > along {
                let o = closest_on_segment(self.nodes[l.start].pos, self.nodes[l.end].pos, p);
                let (dx, dy, dz) = (o[0] - p[0], o[1] - p[1], o[2] - p[2]);
                let d = (dz * dz + dx * dx) + dy * dy;
                if d_in > d {
                    d_in = d;
                    l_in = Some(i);
                }
            } else {
                let (u, v) = (lat - 0.5, along - 0.5);
                let ds = v * v + u * u;
                let abs = |x: f32| if 0.0 > x { -0.0 - x } else { x };
                if abs(d_out) > abs(ds) {
                    d_out = ds;
                    l_out = Some(i);
                }
            }
        }
        l_in.or(l_out)
    }

    /// `0xa1dd70`: the position of `p` on `link`.
    pub fn position_on(&self, link: usize, p: [f32; 3]) -> Position {
        Position { link, lateral: self.lateral(link, p), along: self.along(link, p) }
    }

    /// `0xa1d5d0` and `0xa1d600`: how far the lane extends on each side of the racing line at a node, metres (a node without extra: half the
    /// width each side; all 3,954 nodes of the game have one).
    pub fn line_bounds(&self, node: usize) -> (f32, f32) {
        let n = &self.nodes[node];
        let Some(f) = n.frac else { return (n.width * -0.5, n.width * 0.5) };
        ((n.width * f) * -1.0, (1.0 - f) * n.width)
    }

    /// `0x528570`: the offset from the racing line the driving context wants (`ctx+0x6c`): the signed distance in x and z between the lane
    /// point of the position and the racing line at the same along, clamped to the lane on both sides.
    pub fn desired_offset(&self, p: &Position) -> f32 {
        let l = &self.links[p.link];
        let (hi_e, hi_s) = (self.line_bounds(l.end).1, self.line_bounds(l.start).1);
        let hi = hi_s + (hi_e - hi_s) * p.along;
        let (lo_e, lo_s) = (self.line_bounds(l.end).0, self.line_bounds(l.start).0);
        let lo = lo_s + (lo_e - lo_s) * p.along;
        let (rs, re) = (self.nodes[l.start].racing_point(), self.nodes[l.end].racing_point());
        let rp = [rs[0] + (re[0] - rs[0]) * p.along, rs[1] + (re[1] - rs[1]) * p.along, rs[2] + (re[2] - rs[2]) * p.along];
        let w = self.world(p);
        let (dx, dz) = (w[0] - rp[0], w[2] - rp[2]);
        let dist = (dz * dz + dx * dx).sqrt();
        if dist <= 1.0e-6 {
            return 0.0;
        }
        let cross = dz * (re[0] - rs[0]) - (re[2] - rs[2]) * dx;
        let d = (if cross > 0.0 { -1.0 } else { 1.0 }) * dist;
        if lo > d {
            lo
        } else if d > hi {
            hi
        } else {
            d
        }
    }
}

/// `0xa1d460`: the point of the segment `a`-`b` nearest to `p`.
fn closest_on_segment(a: [f32; 3], b: [f32; 3], p: [f32; 3]) -> [f32; 3] {
    let (dx, dy, dz) = (b[0] - a[0], b[1] - a[1], b[2] - a[2]);
    let len2 = (dx * dx + dz * dz) + dy * dy;
    let k = -1.0 / len2;
    let dot = (dx * (a[0] - p[0]) + dz * (a[2] - p[2])) + dy * (a[1] - p[1]);
    let t = k * dot;
    if !(0.0 < t) {
        a
    } else if !(t < 1.0) {
        b
    } else {
        [a[0] + dx * t, a[1] + dy * t, dz * t + a[2]]
    }
}
