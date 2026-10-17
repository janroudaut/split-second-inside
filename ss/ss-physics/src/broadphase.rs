//! Incremental 3-axis sweep and prune, the scheme of `hkp3AxisSweep` (docs/12 section 5: the class has no RTTI, so the scheme
//! is [inf] from the border class and Havok's public design). Endpoints stay sorted on each axis; moving a box bubbles its
//! endpoints and every crossing re-tests the pair on all three axes.
use std::collections::BTreeSet;

use crate::math::Aabb;

#[derive(Clone, Copy, Debug)]
struct End {
    v: f32,
    id: u32,
    max: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Broadphase {
    axes: [Vec<End>; 3],
    boxes: Vec<Option<Aabb>>,
    pairs: BTreeSet<(u32, u32)>,
    added: Vec<(u32, u32)>,
    removed: Vec<(u32, u32)>,
}

fn key(a: u32, b: u32) -> (u32, u32) {
    if a < b { (a, b) } else { (b, a) }
}

fn less(a: &End, b: &End) -> bool {
    // min endpoints sort before max endpoints at equal value so touching boxes overlap; ids break ties
    (a.v, a.max, a.id) < (b.v, b.max, b.id)
}

impl Broadphase {
    pub fn new() -> Broadphase {
        Broadphase::default()
    }

    pub fn pairs(&self) -> &BTreeSet<(u32, u32)> {
        &self.pairs
    }

    /// Pairs created and destroyed since the last call, in deterministic order.
    pub fn take_changes(&mut self) -> (Vec<(u32, u32)>, Vec<(u32, u32)>) {
        (core::mem::take(&mut self.added), core::mem::take(&mut self.removed))
    }

    pub fn contains(&self, id: u32) -> bool {
        self.boxes.get(id as usize).is_some_and(|b| b.is_some())
    }

    pub fn aabb(&self, id: u32) -> Option<Aabb> {
        self.boxes.get(id as usize).copied().flatten()
    }

    fn overlap3(&self, a: u32, b: u32) -> bool {
        match (self.boxes[a as usize], self.boxes[b as usize]) {
            (Some(x), Some(y)) => x.overlaps(&y),
            _ => false,
        }
    }

    pub fn add(&mut self, id: u32, bb: Aabb) {
        if self.boxes.len() <= id as usize {
            self.boxes.resize(id as usize + 1, None);
        }
        assert!(self.boxes[id as usize].is_none(), "broadphase id in use");
        self.boxes[id as usize] = Some(bb);
        for k in 0..3 {
            for e in [End { v: bb.min.get(k), id, max: false }, End { v: bb.max.get(k), id, max: true }] {
                let pos = self.axes[k].partition_point(|x| less(x, &e));
                self.axes[k].insert(pos, e);
            }
        }
        for other in 0..self.boxes.len() as u32 {
            if other != id && self.overlap3(id, other) {
                self.pairs.insert(key(id, other));
                self.added.push(key(id, other));
            }
        }
    }

    pub fn remove(&mut self, id: u32) {
        for k in 0..3 {
            self.axes[k].retain(|e| e.id != id);
        }
        self.boxes[id as usize] = None;
        let gone: Vec<(u32, u32)> = self.pairs.iter().filter(|p| p.0 == id || p.1 == id).copied().collect();
        for p in gone {
            self.pairs.remove(&p);
            self.removed.push(p);
        }
    }

    /// Moves the box of `id`; endpoint order on the moving direction keeps the stored box valid at every step.
    pub fn update(&mut self, id: u32, bb: Aabb) {
        let old = self.boxes[id as usize].expect("unknown id");
        for k in 0..3 {
            let right = bb.min.get(k) + bb.max.get(k) > old.min.get(k) + old.max.get(k);
            let order = if right { [true, false] } else { [false, true] };
            for is_max in order {
                let nv = if is_max { bb.max.get(k) } else { bb.min.get(k) };
                self.move_end(k, id, is_max, nv);
            }
        }
    }

    fn move_end(&mut self, k: usize, id: u32, is_max: bool, nv: f32) {
        let mut i = self.axes[k].iter().position(|e| e.id == id && e.max == is_max).expect("endpoint");
        self.axes[k][i].v = nv;
        {
            let b = self.boxes[id as usize].as_mut().unwrap();
            let mut min = b.min;
            let mut max = b.max;
            if is_max { max.set(k, nv) } else { min.set(k, nv) }
            *b = Aabb::new(min, max);
        }
        loop {
            if i > 0 && less(&self.axes[k][i], &self.axes[k][i - 1]) {
                let (a, b) = (self.axes[k][i], self.axes[k][i - 1]);
                self.axes[k].swap(i, i - 1);
                self.crossed(a, b);
                i -= 1;
            } else if i + 1 < self.axes[k].len() && less(&self.axes[k][i + 1], &self.axes[k][i]) {
                let (a, b) = (self.axes[k][i], self.axes[k][i + 1]);
                self.axes[k].swap(i, i + 1);
                self.crossed(a, b);
                i += 1;
            } else {
                break;
            }
        }
    }

    fn crossed(&mut self, a: End, b: End) {
        if a.id == b.id {
            return;
        }
        let p = key(a.id, b.id);
        let now = self.overlap3(a.id, b.id);
        let had = self.pairs.contains(&p);
        if now && !had {
            self.pairs.insert(p);
            self.added.push(p);
        } else if !now && had {
            self.pairs.remove(&p);
            self.removed.push(p);
        }
    }

    /// Ids whose box overlaps `q`, ascending.
    pub fn query(&self, q: &Aabb) -> Vec<u32> {
        (0..self.boxes.len() as u32).filter(|&i| self.boxes[i as usize].is_some_and(|b| b.overlaps(q))).collect()
    }
}
