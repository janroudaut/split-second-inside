//! The sector visibility rule of the scene renderer (docs/37 section 7): which sectors a view draws and at which detail level.
//!
//! ```text
//!  per view, per sector s (0x7c5570, called by 0x78b0c0 once per view and frame)
//!    c   = sector whose quad A contains the eye (x, z)                    0xae6430, first match in index order, none = -1
//!    d   = distance from (eye x, eye z) to the (x, z) box of s             0x82cc20, negative inside
//!    lvl = 3 if d < High, 2 if d < Mid, 1 if d < Low, else 0               tweaks EnvironmentSS/LODs a, b, c (levels' citylod.params)
//!    lvl = min(lvl, row[c][s])                                             SectorVisibility.xml, 3 when c = -1 or unlisted
//!    lvl = 0 when the 8 corners of quad B extruded over the model's height are outside one of the 6 frustum planes   0x82d3a0
//!  level 0 off, 1 low model, 2 mid, 3 mid + detail (4 detail only); a node is drawn when its box meets the frustum   0x82d7a0
//! ```
use crate::scene::sees_box;

/// `EnvironmentSS/LODs` draw distances and fade ranges (`params/citylod.params` of the level; the defaults are the executable's).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LodDistances {
    pub high: f32,
    pub mid: f32,
    pub low: f32,
    pub high_fade: f32,
    pub low_fade: f32,
}

impl LodDistances {
    /// `.data` defaults at `0xd38a90..` for one view.
    pub const SINGLE: LodDistances = LodDistances { high: 150.0, mid: 300.0, low: 600.0, high_fade: 30.0, low_fade: 60.0 };
    /// `.data` defaults of the `Split Screen` group (`0xd38ab8..`).
    pub const SPLIT: LodDistances = LodDistances { high: 60.0, mid: 120.0, low: 300.0, high_fade: 20.0, low_fade: 40.0 };

    /// The four vertex constants `Detail_FadeIn_*` that `0x7c21c0` writes: near = draw distance - fade range, range = fade range.
    pub fn fade_constants(&self) -> [(&'static str, [f32; 4]); 4] {
        [
            ("Detail_FadeIn_nearDistance", [self.high - self.high_fade, 0.0, 0.0, 1.0]),
            ("Detail_FadeIn_fadeRange", [self.high_fade, 0.0, 0.0, 1.0]),
            ("Detail_FadeIn_Far_nearDistance", [self.low - self.low_fade, 0.0, 0.0, 1.0]),
            ("Detail_FadeIn_Far_fadeRange", [self.low_fade, 0.0, 0.0, 1.0]),
        ]
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SectorGeom {
    /// Quad A (the camera-sector footprint) and quad B (the frustum footprint) of the sector info, points in the (x, z) plane.
    pub quad_a: [[f32; 2]; 4],
    pub quad_b: [[f32; 2]; 4],
    /// Box of the sector's models: the distance uses x and z, the frustum volume the height.
    pub lo: [f32; 3],
    pub hi: [f32; 3],
}

#[derive(Debug, Clone, Default)]
pub struct SectorMap {
    pub sectors: Vec<SectorGeom>,
    /// `rows[c][s]`: the `SectorVisibility.xml` level of sector `s` seen from sector `c` (0 off, 1 low, 2 mid, 3 anything else).
    /// An empty row clamps nothing.
    pub rows: Vec<Vec<u8>>,
    pub lod: Option<LodDistances>,
}

fn inside_quad(q: &[[f32; 2]; 4], p: [f32; 2]) -> bool {
    let side = |i: usize| {
        let (a, b) = (q[i], q[(i + 1) % 4]);
        (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
    };
    let s: [f32; 4] = std::array::from_fn(side);
    s.iter().all(|&x| x >= 0.0) || s.iter().all(|&x| x <= 0.0)
}

impl SectorMap {
    pub fn lod(&self) -> LodDistances {
        self.lod.unwrap_or(LodDistances::SINGLE)
    }

    /// The first sector whose quad A contains `(x, z)` (`0xae6430`).
    pub fn camera_sector(&self, x: f32, z: f32) -> Option<usize> {
        self.sectors.iter().position(|s| inside_quad(&s.quad_a, [x, z]))
    }

    /// Distance from `(x, z)` to the (x, z) box of sector `i`, negative inside (`0x82cc20`).
    pub fn distance(&self, i: usize, x: f32, z: f32) -> f32 {
        let s = &self.sectors[i];
        let dx = (s.lo[0] - x).max(x - s.hi[0]);
        let dz = (s.lo[2] - z).max(z - s.hi[2]);
        if dx.max(dz) < 0.0 {
            return dx.max(dz);
        }
        (dx.max(0.0).powi(2) + dz.max(0.0).powi(2)).sqrt()
    }

    /// Level of sector `i` from the distance alone and the visibility row of the camera sector.
    fn base_level(&self, i: usize, eye: [f32; 3], cam: Option<usize>) -> u8 {
        let lod = self.lod();
        let d = self.distance(i, eye[0], eye[2]);
        let by_distance = if d < lod.high {
            3
        } else if d < lod.mid {
            2
        } else if d < lod.low {
            1
        } else {
            0
        };
        let row = cam.and_then(|c| self.rows.get(c)).and_then(|r| r.get(i)).copied().unwrap_or(3);
        by_distance.min(row)
    }

    /// The 8 corners of quad B between the bottom and the top of the models against the six planes (`0x82d3a0`).
    pub fn in_frustum(&self, i: usize, planes: &[[f32; 4]; 6]) -> bool {
        let s = &self.sectors[i];
        planes.iter().all(|p| {
            s.quad_b.iter().any(|q| [s.lo[1], s.hi[1]].iter().any(|&y| p[0] * q[0] + p[1] * y + p[2] * q[1] + p[3] >= 0.0))
        })
    }

    /// Level of every sector for the view of the eye `eye` seeing `planes`.
    pub fn levels(&self, eye: [f32; 3], planes: &[[f32; 4]; 6]) -> Vec<u8> {
        let cam = self.camera_sector(eye[0], eye[2]);
        (0..self.sectors.len()).map(|i| if self.base_level(i, eye, cam) != 0 && self.in_frustum(i, planes) { self.base_level(i, eye, cam) } else { 0 }).collect()
    }

    /// Levels for a shadow cascade (`0x7c5930` selects the sectors the cascade's planes see, `0x7c1bd0` gives the level): a sector the main
    /// view draws keeps its level (between 1 and `max_lod`, tweak `Sectors/Shadows/Max Shadow Lod`, default 3), the others take the level
    /// of their distance and row.
    pub fn shadow_levels(&self, eye: [f32; 3], main: &[u8], planes: &[[f32; 4]; 6], max_lod: u8) -> Vec<u8> {
        let cam = self.camera_sector(eye[0], eye[2]);
        (0..self.sectors.len())
            .map(|i| {
                if !self.in_frustum(i, planes) {
                    return 0;
                }
                match main.get(i).copied().unwrap_or(0) {
                    0 => self.base_level(i, eye, cam),
                    l => l.clamp(1, max_lod),
                }
            })
            .collect()
    }
}

/// Whether a node's box meets the frustum: `0x82d7a0` takes, per plane, the box corner the normal points to.
pub fn box_visible(planes: &[[f32; 4]; 6], lo: [f32; 3], hi: [f32; 3]) -> bool {
    sees_box(planes, lo, hi)
}

/// Which tier of a sector a draw belongs to: the low model (1), the mid part (2) and the detail part (3) of the mid / detail model.
pub const TIER_LOW: u8 = 1;
pub const TIER_MID: u8 = 2;
pub const TIER_DETAIL: u8 = 3;

/// Level 1 draws the low model, 2 the mid part, 3 the mid and the detail parts, 4 the detail part alone.
pub fn tier_drawn(level: u8, tier: u8) -> bool {
    match (level, tier) {
        (1, TIER_LOW) | (2, TIER_MID) | (3, TIER_MID | TIER_DETAIL) | (4, TIER_DETAIL) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: f32, z: f32, s: f32) -> [[f32; 2]; 4] {
        [[x, z], [x + s, z], [x + s, z + s], [x, z + s]]
    }

    fn map() -> SectorMap {
        let g = |x: f32| SectorGeom { quad_a: square(x, 0.0, 100.0), quad_b: square(x - 10.0, -10.0, 120.0), lo: [x, 0.0, 0.0], hi: [x + 100.0, 20.0, 100.0] };
        SectorMap { sectors: vec![g(0.0), g(100.0), g(1000.0)], rows: vec![vec![3, 3, 3], vec![1, 3, 3], vec![]], lod: None }
    }

    #[test]
    fn distance_is_negative_inside_and_euclidean_outside() {
        let m = map();
        assert!(m.distance(0, 50.0, 50.0) < 0.0);
        assert_eq!(m.distance(1, 50.0, 50.0), 50.0);
        assert_eq!(m.distance(1, 50.0, 150.0), (50.0f32 * 50.0 + 50.0 * 50.0).sqrt());
    }

    #[test]
    fn the_camera_sector_is_the_first_quad_that_contains_the_eye() {
        let m = map();
        assert_eq!(m.camera_sector(50.0, 50.0), Some(0));
        assert_eq!(m.camera_sector(150.0, 50.0), Some(1));
        assert_eq!(m.camera_sector(500.0, 50.0), None);
    }

    #[test]
    fn levels_follow_the_distance_thresholds_and_the_row_of_the_camera_sector() {
        let m = map();
        let all = [[0.0, 0.0, 0.0, 1.0]; 6];
        assert_eq!(m.levels([50.0, 5.0, 50.0], &all), vec![3, 3, 0]);
        // from sector 1 the row says sector 0 is shown low only
        assert_eq!(m.levels([150.0, 5.0, 50.0], &all)[0], 1);
        // sector 2 is 850 m away: beyond the 600 m low distance
        let mut far = m.clone();
        far.lod = Some(LodDistances { low: 1500.0, ..LodDistances::SINGLE });
        assert_eq!(far.levels([50.0, 5.0, 50.0], &all)[2], 1);
    }

    #[test]
    fn a_sector_outside_a_plane_is_dropped() {
        let m = map();
        let behind = [[0.0, 0.0, 1.0, -5000.0], [0.0, 0.0, 0.0, 1.0], [0.0, 0.0, 0.0, 1.0], [0.0, 0.0, 0.0, 1.0], [0.0, 0.0, 0.0, 1.0], [0.0, 0.0, 0.0, 1.0]];
        assert!(m.levels([50.0, 5.0, 50.0], &behind).iter().all(|&l| l == 0));
    }

    #[test]
    fn tiers() {
        let on = |l: u8| [TIER_LOW, TIER_MID, TIER_DETAIL].map(|t| tier_drawn(l, t));
        assert_eq!(on(0), [false, false, false]);
        assert_eq!(on(1), [true, false, false]);
        assert_eq!(on(2), [false, true, false]);
        assert_eq!(on(3), [false, true, true]);
        assert_eq!(on(4), [false, false, true]);
    }

    #[test]
    fn shadow_levels_keep_the_main_level_and_fill_the_rest_by_distance() {
        let m = map();
        let all = [[0.0, 0.0, 0.0, 1.0]; 6];
        let s = m.shadow_levels([50.0, 5.0, 50.0], &[0, 2, 0], &all, 3);
        assert_eq!(s, vec![3, 2, 0]);
        assert_eq!(m.shadow_levels([50.0, 5.0, 50.0], &[3, 3, 0], &all, 2)[0], 2);
    }
}
