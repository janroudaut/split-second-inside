//! Car locator of the AI route planner (`DrivingAI::cRoutePlanner` update, SSAI override `0x52dd90`): which link of the lane a world point belongs to.
//!
//! * `Lane::search` is `0xa1aab0`: candidates are the links whose box overlaps the cube of half-size `radius` around the point (the box tree's
//!   collector `0xa1a760` tests node boxes with `0x577700`; leaves are the link boxes), kept when the section test agrees with `flag`
//!   (section extra word 0 >= 0.01), ranked by the 3D distance from the point to the link's bilinear patch evaluated at the point's own lateral
//!   and along coordinates; links within `vgap` metres vertically form the "near" class, the others the "far" class.
//! * `Lane::nearest` is `0xa1a1a0` (every link, early exit under 1e-6) on the metric `Lane::dist2` (`0xa1cd30`).
//!
//! The base-class update `0xa47f10` with its search `0xa1a860` and quad test `0xa1be20` is not used: the only vtables that hold it are the base
//! class's own, and both derived planners (racers and Nemesis trucks) override the update with `0x52dd90`.
//! Candidate order is the link index order (the exe's is the tree traversal order, which only matters on exact distance ties) **[inf]**.
#![allow(clippy::manual_clamp)]

use crate::lane::Lane;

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
}
