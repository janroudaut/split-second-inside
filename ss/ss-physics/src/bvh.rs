//! Static triangle BVH. Stands in for Havok's MOPP (a compressed bytecode BVH built over `hkpExtendedMeshShape`, docs/16):
//! same job (AABB and ray queries over triangles), different encoding. The MOPP bytecode itself is not decoded [?].
use crate::math::{Aabb, V3};

#[derive(Clone, Debug)]
struct Node {
    aabb: Aabb,
    /// Internal: index of the left child (right = left + 1). Leaf: first slot in `order`.
    first: u32,
    /// 0 = internal node.
    count: u32,
}

#[derive(Clone, Debug)]
pub struct Bvh {
    nodes: Vec<Node>,
    order: Vec<u32>,
    boxes: Vec<Aabb>,
}

const LEAF: usize = 4;

impl Bvh {
    /// Median split on the longest axis of the centroid box; ties keep input order, so the tree is deterministic.
    pub fn build(boxes: &[Aabb]) -> Bvh {
        let mut order: Vec<u32> = (0..boxes.len() as u32).collect();
        let mut nodes = Vec::new();
        if !boxes.is_empty() {
            nodes.push(Node { aabb: boxes[0], first: 0, count: 0 });
            Self::split(&mut nodes, &mut order, boxes, 0, 0, boxes.len());
        }
        Bvh { nodes, order, boxes: boxes.to_vec() }
    }

    fn split(nodes: &mut Vec<Node>, order: &mut [u32], boxes: &[Aabb], node: usize, lo: usize, hi: usize) {
        let mut bb = boxes[order[lo] as usize];
        let mut cb = Aabb::new(bb.center(), bb.center());
        for &i in &order[lo + 1..hi] {
            bb = bb.union(&boxes[i as usize]);
            let c = boxes[i as usize].center();
            cb = Aabb::new(cb.min.min(c), cb.max.max(c));
        }
        nodes[node].aabb = bb;
        if hi - lo <= LEAF {
            nodes[node].first = lo as u32;
            nodes[node].count = (hi - lo) as u32;
            return;
        }
        let e = cb.max - cb.min;
        let axis = if e.x >= e.y && e.x >= e.z { 0 } else if e.y >= e.z { 1 } else { 2 };
        order[lo..hi].sort_by(|&a, &b| {
            let (ca, cb) = (boxes[a as usize].center().get(axis), boxes[b as usize].center().get(axis));
            ca.partial_cmp(&cb).unwrap_or(core::cmp::Ordering::Equal).then(a.cmp(&b))
        });
        let mid = (lo + hi) / 2;
        let l = nodes.len();
        nodes.push(Node { aabb: bb, first: 0, count: 0 });
        nodes.push(Node { aabb: bb, first: 0, count: 0 });
        nodes[node].first = l as u32;
        Self::split(nodes, order, boxes, l, lo, mid);
        Self::split(nodes, order, boxes, l + 1, mid, hi);
    }

    pub fn bounds(&self) -> Option<Aabb> {
        self.nodes.first().map(|n| n.aabb)
    }

    /// Primitive indices whose box overlaps `q`, in tree order.
    pub fn query(&self, q: &Aabb, out: &mut Vec<u32>) {
        if self.nodes.is_empty() {
            return;
        }
        let mut stack = vec![0usize];
        while let Some(n) = stack.pop() {
            let node = &self.nodes[n];
            if !node.aabb.overlaps(q) {
                continue;
            }
            if node.count > 0 {
                let leaf = &self.order[node.first as usize..(node.first + node.count) as usize];
                out.extend(leaf.iter().copied().filter(|&i| self.boxes[i as usize].overlaps(q)));
            } else {
                stack.push(node.first as usize + 1);
                stack.push(node.first as usize);
            }
        }
    }

    /// Primitives whose box the segment `from + t*dir`, `t` in `[0, tmax]`, crosses; unordered, the caller keeps the nearest hit.
    pub fn query_ray(&self, from: V3, dir: V3, tmax: f32, out: &mut Vec<u32>) {
        if self.nodes.is_empty() {
            return;
        }
        let mut stack = vec![0usize];
        while let Some(n) = stack.pop() {
            let node = &self.nodes[n];
            if node.aabb.ray(from, dir, tmax).is_none() {
                continue;
            }
            if node.count > 0 {
                let leaf = &self.order[node.first as usize..(node.first + node.count) as usize];
                out.extend(leaf.iter().copied().filter(|&i| self.boxes[i as usize].ray(from, dir, tmax).is_some()));
            } else {
                stack.push(node.first as usize + 1);
                stack.push(node.first as usize);
            }
        }
    }
}
