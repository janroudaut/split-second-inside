//! The link search of the respot (`0x44b8c0`, docs/51 section 6.18): from the link the car was last tracked on, the open link that may take a respot, then the first link
//! from there whose start has room (a free lateral slot, ground under it, no car in the way).
//!
//! Every function is the transcription of one executable function; the address is in its comment and the values are compared with the interpreter on real tracks
//! (`tools/ai/golden_respot.py`, `ss-sandbox/tests/respot.rs`). The queries that reach the physics world (`0x449580`, `0x449e50`) are the [`Probe`] trait.
#![allow(clippy::manual_clamp)]

use crate::lane::Lane;

/// `0xbc07ac`: a section whose first extra float reaches this is open (a closed route has 0).
pub const OPEN_AT: f32 = 0.01;
/// `0xc516d8`: the successor preference of the search treats a section above this as open.
const PREFER_AT: f32 = 0.0001;
/// `0xba3850`: a car this close along the link (metres) takes a lateral slot.
const SLOT_REACH_M: f32 = 3.0;
/// `0xd0dd7c`: the car stands this far above the ground along its normal.
pub const LIFT_M: f32 = 0.2;
/// Iterations after which the search takes the spot even when `Probe::clear` refuses it (`0xc8` at `0x44aff8`), and after which it gives up (`0x7d0`, `0x834`).
const FORCE_AFTER: u32 = 0xc8;
const GIVE_UP_AFTER: u32 = 0x834;
/// Guard on the loops of the walks: the executable recurses without bound on a cycle of closed sections (a hang), so a link already on the recursion path ends the branch.
const GUARD: usize = 4096;

impl Lane {
    fn sec_open(&self, s: usize) -> bool {
        f32::from_bits(self.sections[s].extra[0]) >= OPEN_AT
    }

    fn start_flags(&self, link: usize) -> [u8; 4] {
        self.nodes[self.links[link].start].flags
    }

    /// `0x4496a0`: the start node of the link allows a respot.
    pub fn link_ok(&self, link: usize) -> bool {
        self.start_flags(link)[0] != 0
    }

    /// `0x44aa60(link, skip_own, back)`: the first link of the nearest open section ahead (last link of the nearest one behind when the start node flag or `back` says so).
    pub fn find_open(&self, link: usize, skip_own: bool, back: bool) -> Option<usize> {
        self.find_open_at(link, skip_own, back, &mut Vec::new())
    }

    fn find_open_at(&self, link: usize, skip_own: bool, back: bool, path: &mut Vec<(usize, bool)>) -> Option<usize> {
        let s = self.links[link].section;
        if !skip_own && self.sec_open(s) {
            return Some(link);
        }
        if path.contains(&(link, back)) {
            return None;
        }
        path.push((link, back));
        let r = self.find_open_in(link, s, back, path);
        path.pop();
        r
    }

    fn find_open_in(&self, link: usize, s: usize, back: bool, path: &mut Vec<(usize, bool)>) -> Option<usize> {
        let sec = &self.sections[s];
        if self.start_flags(link)[1] != 0 || back {
            if let Some(&p) = sec.prev.iter().find(|&&p| self.sec_open(p)) {
                return Some(self.sections[p].last);
            }
            return sec.prev.iter().find_map(|&p| self.find_open_at(self.sections[p].last, false, back, path));
        }
        if let Some(&n) = sec.next.iter().find(|&&n| self.sec_open(n)) {
            return Some(self.sections[n].first);
        }
        let mut flag = back;
        for &n in &sec.next {
            let first = self.sections[n].first;
            if !self.sec_open(n) && self.start_flags(first)[1] != 0 {
                flag = true;
            }
            if let Some(r) = self.find_open_at(first, false, flag, path) {
                return Some(r);
            }
        }
        None
    }

    /// `0x44b400`: from a link that does not allow a respot, the link that does, walking back along the lane when the start node flag says so, else ahead, and across to
    /// the nearest open section when the neighbours have none.
    pub fn walk(&self, link: usize) -> Option<usize> {
        self.walk_at(link, &mut Vec::new())
    }

    fn walk_at(&self, l: usize, path: &mut Vec<usize>) -> Option<usize> {
        if self.start_flags(l)[0] != 0 {
            return Some(l);
        }
        if path.contains(&l) {
            return None;
        }
        path.push(l);
        let r = self.walk_from(l, path);
        path.pop();
        r
    }

    fn walk_from(&self, mut l: usize, path: &mut Vec<usize>) -> Option<usize> {
        for _ in 0..GUARD {
            let flags = self.start_flags(l);
            if flags[0] != 0 {
                return Some(l);
            }
            let d = &self.links[l];
            if flags[1] != 0 {
                for &p in &d.prev {
                    let skip = self.links[p].section != d.section && self.sec_open(d.section) && !self.sec_open(self.links[p].section);
                    if let Some(r) = (!skip).then(|| self.walk_at(p, path)).flatten() {
                        return Some(r);
                    }
                }
                match self.find_open(l, true, false) {
                    Some(r) if r == l => return Some(l),
                    Some(r) => l = r,
                    None => return None,
                }
            } else {
                for &n in &d.next {
                    let other = self.links[n].section != d.section;
                    let skip_section = other && self.sec_open(d.section) && !self.sec_open(self.links[n].section);
                    let nf = self.start_flags(n);
                    let skip = skip_section || (nf[0] == 0 && nf[1] != 0);
                    if let Some(r) = (!skip).then(|| self.walk_at(n, path)).flatten() {
                        return Some(r);
                    }
                }
                match self.find_open(l, true, false) {
                    Some(r) => l = r,
                    None => return None,
                }
            }
        }
        None
    }

    /// `0x44b5a0`: the link the search starts from: `link` itself when its section is open and its start allows a respot, the walk's link when it does not, and the
    /// nearest open section's end link when the section is closed.
    pub fn open_link(&self, link: usize) -> Option<usize> {
        let s = self.links[link].section;
        if self.sec_open(s) {
            return if self.link_ok(link) { Some(link) } else { self.walk(link) };
        }
        if let Some(r) = ((self.sections[s].extra[3] >> 8) & 0xff == 0).then(|| self.walk(link)).flatten() {
            return Some(r);
        }
        let sec = &self.sections[s];
        if self.start_flags(link)[1] != 0 {
            if let Some(&p) = sec.prev.iter().find(|&&p| self.sec_open(p)) {
                return Some(self.sections[p].last);
            }
            return sec.prev.iter().find_map(|&p| self.find_open(self.sections[p].last, false, false));
        }
        if let Some(&n) = sec.next.iter().find(|&&n| self.sec_open(n)) {
            return Some(self.sections[n].first);
        }
        let mut flag = false;
        for &n in &sec.next {
            let first = self.sections[n].first;
            if !self.sec_open(n) && self.start_flags(first)[1] != 0 {
                flag = true;
            }
            if let Some(r) = self.find_open(first, false, flag) {
                return Some(r);
            }
        }
        None
    }

    /// `0x44ac20`, the step to the next candidate: backwards when the start node flag says so, else ahead; the first successor that stays in the section or leads into an
    /// open one (`0xc516d8`), else the last one tried. `None` when the link has no successor ahead (the check is on the next list in both directions).
    fn step(&self, l: usize) -> Option<usize> {
        let d = &self.links[l];
        d.next.first()?;
        let list = if self.start_flags(l)[1] != 0 { &d.prev } else { &d.next };
        let mut pick = l;
        for &c in list {
            pick = c;
            let cs = self.links[c].section;
            if cs == d.section || f32::from_bits(self.sections[cs].extra[0]) > PREFER_AT {
                break;
            }
        }
        Some(pick)
    }
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// `0x449a10(own, out, link, along, cars, crash, ...)`: the spot at fraction `along` of the link, in the middle of its width, or in the free lateral slot nearest to the
/// middle when cars stand within 3 m of it. `None` when every slot is taken; the point is then left where it was. `cars[k]` is the position of racer `k`; `own` is skipped.
pub fn slot(lane: &Lane, own: usize, link: usize, along: f32, crash: [f32; 3], cars: &[[f32; 3]]) -> Option<[f32; 3]> {
    let lat = lane.lateral(link, crash);
    let len = lane.length_at(link, lat) * along;
    let l = &lane.links[link];
    let (s, e) = (&lane.nodes[l.start], &lane.nodes[l.end]);
    let (sl, el, sr, er) = (s.edge(-0.5), e.edge(-0.5), s.edge(0.5), e.edge(0.5));
    let a: [f32; 3] = std::array::from_fn(|k| sl[k] + (el[k] - sl[k]) * along);
    let b: [f32; 3] = std::array::from_fn(|k| sr[k] + (er[k] - sr[k]) * along);
    let d = sub(b, a);
    let width = f64::from((d[2] * d[2] + d[1] * d[1]) + d[0] * d[0]).sqrt() as f32;
    let mut n = (width * 0.4) as i32;
    let nf_cars = n as f32;
    n = if n < 1 { 1 } else if n as usize > cars.len() { cars.len() as i32 } else { n };
    let inv = 1.0 / n as f32;
    let mut mask = 0u32;
    for (i, q) in cars.iter().enumerate() {
        if i == own {
            continue;
        }
        let cl = lane.lateral(link, *q);
        let ahead = len - lane.along(link, *q) * lane.length_at(link, cl);
        if SLOT_REACH_M > ahead.abs() {
            let k = (cl * nf_cars) as i32;
            let k = if k < 0 { 0 } else if k > n - 1 { n - 1 } else { k };
            mask |= 1 << k;
        }
    }
    if mask == 0 {
        return Some(std::array::from_fn(|k| (b[k] + a[k]) * 0.5));
    }
    if n <= 0 {
        return None;
    }
    let h = n >> 1;
    let (mut best, mut best_neg_k) = (-1i32, 1i32);
    for k in 0..n {
        if mask & (1 << k) != 0 {
            continue;
        }
        let neg_k = -k;
        let mut cur = best - h;
        let dist = if k - h < 0 { neg_k + h } else { k - h };
        if cur < 0 {
            cur = best_neg_k + h;
        }
        if dist < cur {
            best = k;
            best_neg_k = neg_k;
        }
    }
    if best == -1 {
        return None;
    }
    let f = (best as f32 + 0.5) * inv;
    let f = if 0.2 > f { 0.2 } else if f > 0.8 { 0.8 } else { f };
    Some(std::array::from_fn(|k| d[k] * f + a[k]))
}

/// The queries of the search that reach the physics world.
pub trait Probe {
    /// `0x449580`: a ray from 2.5 m above the point to 15 m below it; the height of the hit and its normal.
    fn ground(&self, p: [f32; 3]) -> Option<(f32, [f32; 3])>;
    /// `0x449e50`: the spot at `p`, facing `dir`, is clear of the other cars (the executable casts the car's corners against the shapes within 50 m).
    fn clear(&self, link: usize, p: [f32; 3], dir: [f32; 3]) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pick {
    pub link: usize,
    /// The car's reference point above the ground, `LIFT_M` along the ground normal (the applier adds the lift once more: `0x44b9b0`).
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    /// Metres of link centre line walked over before the spot was found (the output `0x44ac20` adds to its distance argument).
    pub moved: f32,
}

/// `0x44ac20`: from `start` (the output of [`Lane::open_link`]), the first link whose start node allows a respot, has a free slot, ground under it and room; the next
/// candidate is [`Lane::step`]. `None` after `0x834` links or at the end of the lane. `cars` are the positions of all racers, `own` the index of this one.
pub fn choose(lane: &Lane, probe: &dyn Probe, own: usize, start: usize, crash: [f32; 3], cars: &[[f32; 3]]) -> Option<Pick> {
    let (mut l, mut total, mut moved) = (start, 0u32, 0.0f32);
    loop {
        if lane.link_ok(l) {
            let k = &lane.links[l];
            let (s, e) = (lane.nodes[k.start].pos, lane.nodes[k.end].pos);
            let mut pos = s;
            if let Some(p) = slot(lane, own, l, 0.0, crash, cars) {
                pos = p;
            }
            if let Some((y, n)) = probe.ground(pos) {
                pos[1] = y;
                let p: [f32; 3] = std::array::from_fn(|i| pos[i] + n[i] * LIFT_M);
                if probe.clear(l, p, sub(e, s)) || total > FORCE_AFTER {
                    return Some(Pick { link: l, pos: p, normal: n, moved });
                }
            }
        }
        lane.links[l].next.first()?;
        if total > GIVE_UP_AFTER {
            return None;
        }
        moved += lane.links[l].lengths[2];
        l = lane.step(l)?;
        total += 1;
    }
}

/// `0x44b8c0`, mode 0: the respot of a car last tracked on `last` (the nearest link to the crash when it was never tracked).
pub fn respot(lane: &Lane, probe: &dyn Probe, own: usize, last: Option<usize>, crash: [f32; 3], cars: &[[f32; 3]]) -> Option<Pick> {
    let from = match last {
        Some(l) => l,
        None => lane.nearest(crash).0?,
    };
    choose(lane, probe, own, lane.open_link(from)?, crash, cars)
}

/// Metres ahead of the car along the lane that its heading aims at after a respot (`Respot direction lookahead`, `0xd0670c`, read by `0x439070`).
pub const LOOKAHEAD_M: f32 = 50.0;

/// `0x439070`: the unit vector from `p` (on `link`) to the lane's centre line `LOOKAHEAD_M` ahead of its projection on the link. At a fork the first successor is taken
/// **[inf]** (`0xa1c780` ranks them by heading). `None` at the end of the lane.
pub fn heading(lane: &Lane, link: usize, p: [f32; 3]) -> Option<[f32; 3]> {
    let (a, b) = (lane.nodes[lane.links[link].start].pos, lane.nodes[lane.links[link].end].pos);
    let d = sub(b, a);
    let len2 = (d[0] * d[0] + d[2] * d[2]) + d[1] * d[1];
    let t = if len2 > 0.0 { (((d[0] * (p[0] - a[0]) + d[2] * (p[2] - a[2])) + d[1] * (p[1] - a[1])) / len2).clamp(0.0, 1.0) } else { 0.0 };
    let mut left = LOOKAHEAD_M;
    let (mut l, mut frac) = (link, t);
    loop {
        let len = lane.links[l].lengths[2];
        let rest = (1.0 - frac) * len;
        if rest >= left || lane.links[l].next.is_empty() {
            frac = if len > 0.0 { (frac + left / len).min(1.0) } else { 1.0 };
            break;
        }
        left -= rest;
        let sec = lane.links[l].section;
        l = *lane.links[l].next.iter().find(|&&n| lane.links[n].section == sec).unwrap_or(&lane.links[l].next[0]);
        frac = 0.0;
    }
    let (a, b) = (lane.nodes[lane.links[l].start].pos, lane.nodes[lane.links[l].end].pos);
    let target: [f32; 3] = std::array::from_fn(|k| (b[k] - a[k]) * frac + a[k]);
    let v = sub(target, p);
    let n = ((v[0] * v[0] + v[1] * v[1]) + v[2] * v[2]).sqrt();
    (n > 0.0).then(|| [v[0] / n, v[1] / n, v[2] / n])
}
