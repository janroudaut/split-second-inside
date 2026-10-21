//! The AI track as the navigator sees it (`SSAITrack::cTrack` and `DrivingAI::cTrackNavigator`, docs/44 section 3): nodes with a frame and a
//! width, links between them with their edge planes, sections of chained links, and a position (`cTrackPosition`) made of a link, a
//! lateral coordinate (0 = the `-side` edge, 1 = the `+side` edge) and an along fraction.
//!
//! Every function is the transcription of one executable function, operation by operation in `f32`; the address is in its comment and the
//! values are compared with the interpreter on real tracks (`tools/ai/golden_lane.py`, `ss-sandbox/tests/lane.rs`).
//! The route (the ordered sections a car follows) is a plain list of section indices; the exe's route planner (`cRoutePlanner`) is not
//! transcribed, the lap route is built by `Lane::lap_route`.
#![allow(clippy::manual_clamp, clippy::assign_op_pattern)]

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// Orientation (x, y, z, w); not always unit length.
    pub quat: [f32; 4],
    pub pos: [f32; 3],
    pub width: f32,
    /// Racing-line fraction of the node extra (`None` when the node has no extra: the racing point is then the position).
    pub frac: Option<f32>,
    /// Word 0 of the node extra (0 in all 3,954 nodes of the game).
    pub extra0: u32,
    /// Bytes `+0x28..+0x2b` of the node extra: can respot here, a direction flag of the respot walk, crash zone, drop zone.
    pub flags: [u8; 4],
    /// Word 9 of the node extra: `Respot Speed Overwrite` in mph (0 in all but 16 of the 3,954 nodes).
    pub respot_speed: f32,
    /// Word 1 of the node extra: the speed in mph an AI car is respotted at from here when above 0 (285 of the 3,954 nodes, docs/51 section 6.19).
    pub ai_respot_mph: f32,
    /// First link into and out of the node (`+0x20` and `+0x30` of the node record): the neighbours of the centre-line spline.
    pub first_in: Option<usize>,
    pub first_out: Option<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub start: usize,
    pub end: usize,
    pub start_plane: [f32; 3],
    pub end_plane: [f32; 3],
    pub left_plane: [f32; 3],
    pub right_plane: [f32; 3],
    /// Lengths of the left edge, the right edge and the centre line.
    pub lengths: [f32; 3],
    pub section: usize,
    pub prev: Vec<usize>,
    pub next: Vec<usize>,
    /// Distance of the start of the link from the start of its section (`0xa1bca0`).
    pub distance: f32,
    /// Box (min, max) the locator's candidate search tests (link record +0x08 and +0x18).
    pub bbox: [[f32; 3]; 2],
    /// Frame of the link (record +0x30).
    pub quat: [f32; 4],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub first: usize,
    pub last: usize,
    pub length: f32,
    pub prev: Vec<usize>,
    pub next: Vec<usize>,
    /// Section extra (16 bytes): word 0 is a float (1.0 in all 344 sections of the game), the bytes of word 3 flag the sections.
    pub extra: [u32; 4],
}

/// `cTrackPosition`: the exe stores a validity byte, the link object, the lateral coordinate, the along fraction and the route.
#[derive(Debug, Clone, PartialEq)]
pub struct Position {
    pub link: usize,
    pub lateral: f32,
    pub along: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Lane {
    pub nodes: Vec<Node>,
    pub links: Vec<Link>,
    pub sections: Vec<Section>,
}

/// `q v conj(q)` as `0x5010f0`: two Hamilton products (`0x500f90`), no normalisation.
pub fn rotate(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    fn mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
        let c = [b[2] * a[1] - b[1] * a[2], b[0] * a[2] - a[0] * b[2], a[0] * b[1] - b[0] * a[1]];
        [
            b[0] * a[3] + a[0] * b[3] + c[0],
            b[1] * a[3] + a[1] * b[3] + c[1],
            b[2] * a[3] + a[2] * b[3] + c[2],
            a[3] * b[3] - (a[0] * b[0] + a[2] * b[2] + b[1] * a[1]),
        ]
    }
    let t = mul(q, [v[0], v[1], v[2], 0.0]);
    let r = mul(t, [-q[0], -q[1], -q[2], q[3]]);
    [r[0], r[1], r[2]]
}

fn dot_zyx(n: [f32; 3], d: [f32; 3]) -> f32 {
    n[2] * d[2] + n[1] * d[1] + n[0] * d[0]
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

impl Node {
    /// Point of the `-side` (`k = -0.5`, `0xa1d6d0`) or `+side` (`k = 0.5`, `0xa1d760`) edge.
    pub fn edge(&self, k: f32) -> [f32; 3] {
        let r = rotate(self.quat, [1.0, 0.0, 0.0]);
        let h = self.width * k;
        [r[0] * h + self.pos[0], r[1] * h + self.pos[1], r[2] * h + self.pos[2]]
    }

    /// Racing-line point (`0xa1db10`): the `-side` edge plus the racing fraction of the way to the `+side` edge.
    pub fn racing_point(&self) -> [f32; 3] {
        let Some(frac) = self.frac else { return self.pos };
        let r = rotate(self.quat, [1.0, 0.0, 0.0]);
        let (hp, hn) = (self.width * 0.5, self.width * -0.5);
        let p1 = [self.pos[0] + r[0] * hp, self.pos[1] + r[1] * hp, self.pos[2] + r[2] * hp];
        let p2 = [self.pos[0] + r[0] * hn, self.pos[1] + r[1] * hn, self.pos[2] + r[2] * hn];
        [(p1[0] - p2[0]) * frac + p2[0], (p1[1] - p2[1]) * frac + p2[1], (p1[2] - p2[2]) * frac + p2[2]]
    }

    /// `0xa1d880`: the racing fraction (0.5 for a node without width, 0 for a node without extra).
    pub fn racing_fraction(&self) -> f32 {
        if self.width == 0.0 {
            return 0.5;
        }
        match self.frac {
            None => 0.0,
            Some(f) => {
                let v = -(f * self.width);
                if v < 0.0 { (-0.0 - v) / self.width } else { v / self.width }
            }
        }
    }
}

impl Lane {
    fn left(&self, link: usize) -> [f32; 3] {
        self.nodes[self.links[link].start].edge(-0.5)
    }
    fn right(&self, link: usize) -> [f32; 3] {
        self.nodes[self.links[link].end].edge(0.5)
    }

    /// Along coordinate of `p` in `link` (`0xa1ba70`): 0 on the start plane, 1 on the end plane.
    pub fn along(&self, link: usize, p: [f32; 3]) -> f32 {
        let l = &self.links[link];
        let ds = dot_zyx(l.start_plane, sub(p, self.left(link)));
        let de = dot_zyx(l.end_plane, sub(p, self.right(link)));
        let sum = de + ds;
        if sum == 0.0 { 0.0 } else { ds / sum }
    }

    /// Lateral coordinate of `p` in `link` (`0xa1bd40`): 0 on the left edge, 1 on the right edge.
    pub fn lateral(&self, link: usize, p: [f32; 3]) -> f32 {
        let l = &self.links[link];
        let dl = dot_zyx(l.left_plane, sub(p, self.left(link)));
        let dr = dot_zyx(l.right_plane, sub(p, self.right(link)));
        let sum = dr + dl;
        if sum == 0.0 { 0.0 } else { dl / sum }
    }

    /// Length of `link` at lateral coordinate `lat` (`0xa1bfd0`, mode 1 of the global `0xd57808`).
    pub fn length_at(&self, link: usize, lat: f32) -> f32 {
        let l = &self.links[link];
        let lat = if 0.0 > lat { 0.0 } else if lat > 1.0 { 1.0 } else { lat };
        (l.lengths[1] - l.lengths[0]) * lat + l.lengths[0]
    }

    /// Length of the links after `link` up to the end of its section (`0xa1d180`).
    pub fn rest_of_section(&self, link: usize, lat: f32) -> f32 {
        let last = self.sections[self.links[link].section].last;
        if link == last {
            return 0.0;
        }
        let mut total = 0.0f32;
        let mut cur = self.links[link].next.first().copied().unwrap_or(last);
        while cur != last {
            total = self.length_at(cur, lat) + total;
            cur = self.links[cur].next.first().copied().unwrap_or(last);
        }
        self.length_at(last, lat) + total
    }

    /// World point of a position (`0x4f3430`): the bilinear patch between the edge points of the two nodes.
    pub fn world(&self, p: &Position) -> [f32; 3] {
        let l = &self.links[p.link];
        let (a, b) = (&self.nodes[l.start], &self.nodes[l.end]);
        let (r0, r1, l0, l1) = (a.edge(0.5), b.edge(0.5), a.edge(-0.5), b.edge(-0.5));
        let t = p.along;
        let mut out = [0.0; 3];
        for k in 0..3 {
            let right = r0[k] + (r1[k] - r0[k]) * t;
            let left = l0[k] + (l1[k] - l0[k]) * t;
            out[k] = (right - left) * p.lateral + left;
        }
        out
    }

    /// Lateral offset from the racing line in metres (`0xa1df40`).
    pub fn offset_m(&self, p: &Position) -> f32 {
        let l = &self.links[p.link];
        let (a, b) = (&self.nodes[l.start], &self.nodes[l.end]);
        let (fa, fb) = (b.racing_fraction(), a.racing_fraction());
        let t0 = p.lateral - (fb + (fa - fb) * p.along);
        let (wb, wa) = (b.width, a.width);
        (wa + (wb - wa) * p.along) * t0
    }

    /// Moves the lateral coordinate toward the racing line shifted by `off` metres (`0xa1de40`), blending with `blend`.
    pub fn set_offset(&self, p: &mut Position, blend: f32, off: f32) {
        let l = &self.links[p.link];
        let (a, b) = (&self.nodes[l.start], &self.nodes[l.end]);
        let (fe, fs) = (b.racing_fraction(), a.racing_fraction());
        let frac = (fe - fs) * p.along + fs;
        let (we, ws) = (b.width, a.width);
        let w = (we - ws) * p.along + ws;
        let target = off / w + frac;
        let diff = p.lateral - target;
        let ad = if 0.0 > diff { -0.0 - diff } else { diff };
        if 0.01 > ad {
            p.lateral = target;
        } else {
            p.lateral = (1.0 - blend) * p.lateral + target * blend;
        }
    }

    /// Advances inside the section of the position by `d` metres, clamped at the end of the section (`0xb24a30`).
    fn advance_in_section(&self, p: &mut Position, mut d: f32) {
        let lat0 = p.lateral;
        let sec = &self.sections[self.links[p.link].section];
        loop {
            let len = self.length_at(p.link, p.lateral);
            let rem = (1.0 - p.along) * len;
            if rem >= d {
                break;
            }
            let closed = self.links[sec.first].prev.first() == Some(&sec.last);
            if !closed && p.link == sec.last {
                break;
            }
            let Some(&next) = self.links[p.link].next.first() else { break };
            d -= rem;
            *p = Position { link: next, lateral: p.lateral, along: 0.0 };
        }
        let l0 = self.length_at(p.link, lat0);
        let cur = self.length_at(p.link, p.lateral) * p.along;
        *p = Position { link: p.link, lateral: lat0, along: (cur + d) / l0 };
    }

    /// Puts the position at the fraction `y` of the section `sec` (from its start when `y < 0.5`, from its end otherwise), lateral `x` (`0xb24cb0`).
    pub fn set_in_section(&self, p: &mut Position, sec: usize, x: f32, y: f32) {
        let s = &self.sections[sec];
        let dist = s.length * y;
        let mut cur;
        if 0.5 > y {
            cur = s.first;
            if cur != s.last {
                loop {
                    let end = self.length_at(cur, x) + self.links[cur].distance;
                    if end > dist {
                        break;
                    }
                    cur = self.links[cur].next.first().copied().unwrap_or(s.last);
                    if cur == s.last {
                        break;
                    }
                }
            }
        } else {
            cur = s.last;
            if cur != s.first {
                loop {
                    if dist > self.links[cur].distance {
                        break;
                    }
                    cur = self.links[cur].prev.first().copied().unwrap_or(s.first);
                    if cur == s.first {
                        break;
                    }
                }
            }
        }
        *p = Position { link: cur, lateral: x, along: 0.0 };
        let rem = dist - self.links[cur].distance;
        if rem > 0.0 {
            self.advance_in_section(p, rem);
        }
    }

    /// Advances along `route` by `d > 0` metres (`0xa46740` forward, `0xa464d0`): within the section when it is long enough, otherwise to the
    /// start of the next section of the route, or to the end of the last one.
    pub fn advance(&self, p: &mut Position, mut d: f32, route: &[usize]) {
        if d <= 0.0 {
            return;
        }
        loop {
            let lat = p.lateral;
            let len = self.length_at(p.link, lat);
            let rem = len * (1.0 - p.along);
            let total = self.rest_of_section(p.link, lat) + rem;
            if total >= d {
                self.advance_in_section(p, d);
                return;
            }
            d -= total;
            let cur = self.links[p.link].section;
            let next = route.iter().position(|&s| s == cur).and_then(|i| route.get(i + 1)).copied();
            match next {
                Some(s) => self.set_in_section(p, s, lat, 0.0),
                None => {
                    self.set_in_section(p, cur, lat, 1.0);
                    return;
                }
            }
        }
    }

    /// The route that follows the lap: the sections from `start`, each followed by the first of its next sections, until the sequence closes.
    pub fn lap_route(&self, start: usize) -> Vec<usize> {
        let mut r = vec![start];
        while let Some(&n) = self.sections[*r.last().unwrap()].next.first() {
            if r.contains(&n) {
                break;
            }
            r.push(n);
        }
        r
    }
}
