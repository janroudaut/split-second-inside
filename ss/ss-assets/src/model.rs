//! `r0108` models (docs/17 section 5). Port of `tools/formats/r0108.py`, same checks.
//!
//! ```text
//!  Variant A (word 1 == 0x10)             Variant B (word 1 != 0x10)
//!  +0x00 0x00080001 | 0x10                +0x00 0x00080001 | W1 | W2 | 0x10
//!  +0x18 ndecl, decls...                  +0x10 G | ptr      (ptr = 0x18 + 24 W2 - 8, W1 = ptr + 36 G)
//!        nnodes, node offsets             +0x18 W2 x 24 B records, G x 36 B groups
//!  root  4 x (count, ptr)  (16-aligned)   W1+8 ndecl, decls...  (the variant A body from here)
//!  node  0x50: 0x88888888 | min | max | centre, radius | bind ptr
//!  bind  16 B: 0, draw ptr, buffer ptr, 4
//!  draw  16 B: 0, count, 0, offset        (u64 words high first; byte offset = offset / 4)
//!  buf   28 B: 0, offset, size, stride, vertex count, 0, 0
//!  bound 0x40: n_rec, rec ptr, 0, 0, sphere, min, max
//!  rec   36 B: entry ptr, 0, -1, count, 0, 0, 0, pass key, 0
//!  entry 32 B: 0, 0, node ptr, 0, decl, material key, 0, 0
//!  stream: index buffer (u16) then vertex buffers; internal after footer [1,0,0,P,0], or external [1,1]
//! ```
use crate::bytes::{err, f16_to_f32, f32_at, need, u32_at};
use crate::Result;

pub const MAGIC: u32 = 0x0008_0001;
const NODE_MARK: u32 = 0x8888_8888;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    A,
    B,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Element {
    pub stream: u32,
    pub offset: u32,
    /// D3DDECLTYPE: 2 FLOAT3, 8 UBYTE4N, 15 FLOAT16_2, 16 FLOAT16_4.
    pub ty: u32,
    /// D3DDECLUSAGE: 0 position, 5 texcoord, 6 tangent, 7 binormal.
    pub usage: u32,
    pub index: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decl {
    pub stride: u32,
    pub elements: Vec<Element>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub center: [f32; 3],
    pub radius: f32,
    pub bind: u32,
    pub draw: Option<usize>,
    pub buffer: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Draw {
    /// Number of u16 indices (triangle list).
    pub count: u32,
    /// Stored value; the byte offset in the index buffer is `offset / 4`.
    pub offset: u32,
}

impl Draw {
    /// Bit 1 of the stored offset marks 32-bit indices (value below 65,536, then a zero half-word); the other draws have `offset % 8 == 0`.
    pub fn wide(&self) -> bool {
        self.offset % 8 == 2
    }

    pub fn first_index(&self) -> usize {
        (self.offset / 8) as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Buffer {
    pub offset: u32,
    pub size: u32,
    pub stride: u32,
    pub count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Member {
    /// Offset of the node, relative to the root (see [`Model::node_offs`]).
    pub node: u32,
    pub decl: u32,
    pub material: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PassRecord {
    pub key: u32,
    pub entries: Vec<Member>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bound {
    pub sphere: [f32; 4],
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub records: Vec<PassRecord>,
}

/// Variant B: three extra vertex streams per buffer (float16 position + normal, bone indices, weights).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuxGroup {
    pub buffer: u32,
    pub c: u32,
    pub m: u32,
    pub size: [u32; 3],
    pub off: [u32; 3],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prefix {
    /// (declaration, 0, element, 2, aux offset, 16)
    pub records: Vec<[u32; 6]>,
    pub groups: Vec<AuxGroup>,
    pub stream_start: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    pub variant: Variant,
    pub decls: Vec<Decl>,
    pub root: usize,
    pub pairs: [(u32, u32); 4],
    pub node_offs: Vec<u32>,
    pub nodes: Vec<Node>,
    pub draws: Vec<Draw>,
    pub buffers: Vec<Buffer>,
    pub bounds: Vec<Bound>,
    pub prefix: Option<Prefix>,
    draws_ptr: Option<u32>,
    buffers_ptr: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamLoc {
    Internal(usize),
    /// Footer `[1, 1]`: the stream is a `.bin` (12-byte header `0, size, 0`) of the `.stream` archive.
    External,
    None,
}

fn sat(a: usize, b: usize) -> usize {
    a.saturating_add(b)
}

fn floats<const N: usize>(d: &[u8], o: usize) -> Result<[f32; N]> {
    let mut v = [0.0; N];
    for (i, x) in v.iter_mut().enumerate() {
        *x = f32_at(d, sat(o, 4 * i))?;
    }
    Ok(v)
}

impl Model {
    pub fn parse(d: &[u8]) -> Result<Model> {
        if d.len() < 0x30 || u32_at(d, 0)? != MAGIC {
            return err("magic", 0);
        }
        let w1 = u32_at(d, 4)?;
        let (variant, body) = if w1 == 0x10 { (Variant::A, 0x18) } else { (Variant::B, sat(w1 as usize, 8)) };
        let prefix = if variant == Variant::B { Some(parse_prefix(d)?) } else { None };
        need(d, sat(body, 4), "header")?;
        let n_decl = u32_at(d, body)?;
        let mut p = body + 4;
        let mut decls = Vec::new();
        for _ in 0..n_decl {
            need(d, sat(p, 12), "decl")?;
            let (stride, zero, ne) = (u32_at(d, p)?, u32_at(d, p + 4)?, u32_at(d, p + 8)?);
            if zero != 0 || ne > 16 {
                return err("decl", p);
            }
            need(d, p + 12 + 20 * ne as usize, "decl")?;
            let mut elements = Vec::new();
            for i in 0..ne as usize {
                let q = p + 12 + 20 * i;
                elements.push(Element {
                    stream: u32_at(d, q)?,
                    offset: u32_at(d, q + 4)?,
                    ty: u32_at(d, q + 8)?,
                    usage: u32_at(d, q + 12)?,
                    index: u32_at(d, q + 16)?,
                });
            }
            decls.push(Decl { stride, elements });
            p += 12 + 20 * ne as usize;
        }
        need(d, p + 4, "n_nodes")?;
        let n_nodes = u32_at(d, p)? as usize;
        need(d, sat(sat(p, 4), 4 * n_nodes), "node table")?;
        let node_offs = (0..n_nodes).map(|i| u32_at(d, p + 4 + 4 * i)).collect::<Result<Vec<_>>>()?;
        let root = ((p + 4 + 4 * n_nodes) | 0xf) + 1;
        need(d, sat(root, 32), "root")?;
        let mut pairs = [(0u32, 0u32); 4];
        for (i, pr) in pairs.iter_mut().enumerate() {
            *pr = (u32_at(d, root + 8 * i)?, u32_at(d, root + 8 * i + 4)?);
        }

        let mut nodes = Vec::new();
        for &o in &node_offs {
            let a = sat(root, o as usize);
            need(d, sat(a, 0x50), "node")?;
            if u32_at(d, a)? != NODE_MARK {
                return err("node", a);
            }
            let v: [f32; 12] = floats(d, a + 0x10)?;
            nodes.push(Node {
                min: [v[0], v[1], v[2]],
                max: [v[4], v[5], v[6]],
                center: [v[8], v[9], v[10]],
                radius: v[11],
                bind: u32_at(d, a + 0x40)?,
                draw: None,
                buffer: None,
            });
        }

        let bounds_pairs: Vec<_> = pairs.iter().filter(|p| p.1 == 0x30 && p.0 > 0).copied().collect();
        let rest: Vec<_> = pairs.iter().filter(|p| p.0 > 0 && p.1 != 0x30).copied().collect();
        let sets: Vec<_> = rest.iter().filter(|p| sets_at(d, sat(root, p.1 as usize), p.0 as usize)).copied().collect();
        let draws_p: Vec<_> =
            rest.iter().filter(|p| !sets.contains(p) && draws_at(d, sat(root, p.1 as usize), p.0 as usize)).copied().collect();

        let mut draws = Vec::new();
        if let Some(&(n, ptr)) = draws_p.first() {
            for i in 0..n as usize {
                let q = root + ptr as usize + 16 * i;
                draws.push(Draw { count: u32_at(d, q + 4)?, offset: u32_at(d, q + 12)? });
            }
        }
        let mut buffers = Vec::new();
        if let Some(&(n, ptr)) = sets.first() {
            for i in 0..n as usize {
                let q = root + ptr as usize + 28 * i;
                buffers.push(Buffer {
                    offset: u32_at(d, q + 4)?,
                    size: u32_at(d, q + 8)?,
                    stride: u32_at(d, q + 12)?,
                    count: u32_at(d, q + 16)?,
                });
            }
        }

        let mut bounds = Vec::new();
        if let Some(&(n_el, ptr)) = bounds_pairs.first() {
            for k in 0..n_el as usize {
                let a = sat(sat(root, ptr as usize), 0x40 * k);
                need(d, sat(a, 0x40), "bounds")?;
                let (n_rec, rec_ptr) = (u32_at(d, a)? as usize, u32_at(d, a + 4)? as usize);
                let v: [f32; 12] = floats(d, a + 0x10)?;
                need(d, sat(sat(root, rec_ptr), 36usize.saturating_mul(n_rec)), "records")?;
                let mut records = Vec::new();
                for i in 0..n_rec {
                    let q = root + rec_ptr + 36 * i;
                    let (eptr, m1, cnt) = (u32_at(d, q)? as usize, u32_at(d, q + 8)?, u32_at(d, q + 12)? as usize);
                    let key = u32_at(d, q + 28)?;
                    if m1 != 0xffff_ffff {
                        return err("record", q);
                    }
                    need(d, sat(sat(root, eptr), 32usize.saturating_mul(cnt)), "members")?;
                    let mut entries = Vec::new();
                    for j in 0..cnt {
                        let e = root + eptr + 32 * j;
                        entries.push(Member { node: u32_at(d, e + 8)?, decl: u32_at(d, e + 16)?, material: u32_at(d, e + 20)? });
                    }
                    records.push(PassRecord { key, entries });
                }
                bounds.push(Bound {
                    sphere: [v[0], v[1], v[2], v[3]],
                    min: [v[4], v[5], v[6]],
                    max: [v[8], v[9], v[10]],
                    records,
                });
            }
        }

        let draws_ptr = draws_p.first().map(|p| p.1);
        let buffers_ptr = sets.first().map(|p| p.1);
        let mut m = Model { variant, decls, root, pairs, node_offs, nodes, draws, buffers, bounds, prefix, draws_ptr, buffers_ptr };
        m.resolve_bindings(d);
        Ok(m)
    }

    fn resolve_bindings(&mut self, d: &[u8]) {
        let (Some(dptr), Some(bptr)) = (self.draws_ptr, self.buffers_ptr) else { return };
        for nd in &mut self.nodes {
            let a = sat(self.root, nd.bind as usize);
            if sat(a, 16) > d.len() {
                continue;
            }
            let (Ok(z), Ok(dp), Ok(bp), Ok(four)) = (u32_at(d, a), u32_at(d, a + 4), u32_at(d, a + 8), u32_at(d, a + 12)) else {
                continue;
            };
            let (dd, bd) = (dp as i64 - dptr as i64, bp as i64 - bptr as i64);
            if z == 0 && four == 4 && dd % 16 == 0 && bd % 28 == 0 && dd >= 0 && bd >= 0 {
                let (i, j) = ((dd / 16) as usize, (bd / 28) as usize);
                if i < self.draws.len() && j < self.buffers.len() {
                    nd.draw = Some(i);
                    nd.buffer = Some(j);
                }
            }
        }
    }

    /// Box of the bounds elements that have records (all of them when none has): the model's header box.
    pub fn header_box(&self) -> Option<([f32; 3], [f32; 3])> {
        let with: Vec<_> = self.bounds.iter().filter(|b| !b.records.is_empty()).collect();
        let els: Vec<_> = if with.is_empty() { self.bounds.iter().collect() } else { with };
        let f = els.first()?;
        let (mut lo, mut hi) = (f.min, f.max);
        for b in &els {
            for k in 0..3 {
                lo[k] = lo[k].min(b.min[k]);
                hi[k] = hi[k].max(b.max[k]);
            }
        }
        Some((lo, hi))
    }

    /// All pass-record entries, flattened.
    pub fn members(&self) -> impl Iterator<Item = (u32, &Member)> {
        self.bounds.iter().flat_map(|b| b.records.iter()).flat_map(|r| r.entries.iter().map(move |e| (r.key, e)))
    }

    /// Where the vertex/index stream lives. Variant A: the u32 at `S-8` equals `len-S` (docs/17 section 5.2).
    pub fn stream_loc(&self, d: &[u8]) -> StreamLoc {
        if let Some(p) = &self.prefix {
            return StreamLoc::Internal(p.stream_start);
        }
        if let Some(end) = self.buffers.iter().map(|b| b.offset as usize + b.size as usize).max() {
            for k in -40i64..=40 {
                let s = d.len() as i64 - (end as i64 + k);
                if s >= 8 && u32_at(d, s as usize - 8).is_ok_and(|v| v as i64 == d.len() as i64 - s) {
                    return StreamLoc::Internal(s as usize);
                }
            }
        }
        match (u32_at(d, d.len().wrapping_sub(8)), u32_at(d, d.len().wrapping_sub(4))) {
            (Ok(1), Ok(1)) if d.len() >= 8 => StreamLoc::External,
            _ => StreamLoc::None,
        }
    }

    /// One mesh per node whose draw and buffer resolve and pass the checks of `meshes()` in r0108.py.
    /// `stream` is the stream bytes only (after the footer, or the `.bin` payload after its 12-byte header).
    pub fn meshes<'a>(&self, stream: &'a [u8]) -> Vec<Mesh<'a>> {
        let Some(min_off) = self.buffers.iter().map(|b| b.offset as usize).min() else { return Vec::new() };
        let ib_len = (min_off / 2 * 2).min(stream.len());
        let ib: Vec<u16> = stream[..ib_len].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let mut node_idx = std::collections::HashMap::new();
        for (i, &o) in self.node_offs.iter().enumerate() {
            node_idx.insert(o, i);
        }
        let mut info: std::collections::HashMap<usize, Vec<(u32, u32, u32)>> = Default::default();
        for (key, e) in self.members() {
            if let Some(&i) = node_idx.get(&e.node) {
                info.entry(i).or_default().push((e.decl, e.material, key));
            }
        }
        let mut out = Vec::new();
        for (i, nd) in self.nodes.iter().enumerate() {
            let (Some(di), Some(bi)) = (nd.draw, nd.buffer) else { continue };
            let Some(list) = info.get(&i) else { continue };
            let (dr, b) = (self.draws[di], self.buffers[bi]);
            let Some(&(decl_i, material, pass)) =
                list.iter().find(|x| self.decls.get(x.0 as usize).is_some_and(|dc| dc.stride == b.stride))
            else {
                continue;
            };
            let decl = &self.decls[decl_i as usize];
            let (first, cnt) = (dr.first_index(), dr.count as usize);
            let wide: Vec<u16>;
            let sl: &[u16] = if dr.wide() {
                // 32-bit indices (value below 65,536, then a zero half-word)
                let Some(r) = stream.get(first * 2..sat(first * 2, cnt * 4)).filter(|r| r.len() == cnt * 4) else { continue };
                let w: Vec<u32> = r.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
                if w.iter().any(|&x| x > 0xFFFF) {
                    continue;
                }
                wide = w.iter().map(|&x| x as u16).collect();
                &wide
            } else {
                let Some(sl) = ib.get(first..sat(first, cnt)) else { continue };
                sl
            };
            let vb_end = b.offset as usize + b.count as usize * b.stride as usize;
            if dr.offset % 8 & !2 != 0 || cnt % 3 != 0 || cnt == 0 || sl.iter().any(|&x| x as u32 >= b.count) || vb_end > stream.len() {
                continue;
            }
            let vb = &stream[b.offset as usize..vb_end];
            let mesh = Mesh { draw: di, node: i, material, pass_key: pass, decl: decl_i as usize, buffer: bi, indices: sl.to_vec(), vertices: vb, stride: b.stride as usize, count: b.count as usize, score: 0.0 };
            let Ok(pos) = mesh.positions(decl) else { continue };
            let mut used = mesh.indices.clone();
            used.sort_unstable();
            used.dedup();
            let score = box_score(&pos, &used, nd);
            out.push(Mesh { score, ..mesh });
        }
        out
    }
}

/// Share of the used vertices inside the node box padded by 5% + 0.05 per axis (independent validation).
fn box_score(pos: &[[f32; 3]], used: &[u16], nd: &Node) -> f64 {
    let inside = used
        .iter()
        .filter(|&&u| {
            let p = pos[u as usize];
            (0..3).all(|k| {
                let (lo, hi) = (nd.min[k] as f64, nd.max[k] as f64);
                let pad = 0.05 * (hi - lo) + 0.05;
                p[k] as f64 >= lo - pad && p[k] as f64 <= hi + pad
            })
        })
        .count();
    inside as f64 / used.len() as f64
}

#[derive(Debug, Clone)]
pub struct Mesh<'a> {
    pub draw: usize,
    pub node: usize,
    pub material: u32,
    pub pass_key: u32,
    pub decl: usize,
    pub buffer: usize,
    /// Triangle list.
    pub indices: Vec<u16>,
    /// `count * stride` bytes of the whole vertex buffer (the indices address into it).
    pub vertices: &'a [u8],
    pub stride: usize,
    pub count: usize,
    /// Share of used vertices inside the node box; > 0.95 for 99.58% of the meshes of the game.
    pub score: f64,
}

impl Mesh<'_> {
    /// Positions of the whole buffer: FLOAT3, or the first three components of FLOAT16_4.
    pub fn positions(&self, decl: &Decl) -> Result<Vec<[f32; 3]>> {
        decode_positions(self.vertices, self.stride, decl)
    }

    /// Min and max of the vertices the indices use.
    pub fn used_extent(&self, decl: &Decl) -> Result<([f32; 3], [f32; 3])> {
        let pos = self.positions(decl)?;
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for &i in &self.indices {
            for k in 0..3 {
                let v = pos[i as usize][k];
                lo[k] = lo[k].min(v);
                hi[k] = hi[k].max(v);
            }
        }
        Ok((lo, hi))
    }

    /// Raw vertex of the buffer.
    pub fn vertex(&self, i: usize) -> &[u8] {
        &self.vertices[i * self.stride..(i + 1) * self.stride]
    }
}

pub fn decode_positions(vb: &[u8], stride: usize, decl: &Decl) -> Result<Vec<[f32; 3]>> {
    let Some(el) = decl.elements.iter().find(|e| e.usage == 0 && e.index == 0) else { return err("no position", 0) };
    let (size, half) = match el.ty {
        2 => (12, false),
        16 => (6, true),
        _ => return err("position type", el.ty as usize),
    };
    let off = el.offset as usize;
    if stride == 0 || off + size > stride {
        return err("position out of stride", off);
    }
    Ok(vb
        .chunks_exact(stride)
        .map(|v| {
            let mut p = [0.0f32; 3];
            for (k, x) in p.iter_mut().enumerate() {
                *x = if half {
                    f16_to_f32(u16::from_le_bytes([v[off + 2 * k], v[off + 2 * k + 1]]))
                } else {
                    f32::from_le_bytes([v[off + 4 * k], v[off + 4 * k + 1], v[off + 4 * k + 2], v[off + 4 * k + 3]])
                };
            }
            p
        })
        .collect())
}

fn sets_at(d: &[u8], a: usize, n: usize) -> bool {
    if sat(a, 28usize.saturating_mul(n)) > d.len() {
        return false;
    }
    (0..n).all(|i| {
        let q = a + 28 * i;
        let w: Option<Vec<u32>> = (0..7).map(|k| u32_at(d, q + 4 * k).ok()).collect();
        let Some(w) = w else { return false };
        let (stride, cnt, size) = (w[3] as u64, w[4] as u64, w[2] as u64);
        w[0] == 0 && w[5] == 0 && w[6] == 0 && stride % 4 == 0 && (4..=256).contains(&stride) && stride * cnt <= size && size < stride * cnt + 16
    })
}

fn draws_at(d: &[u8], a: usize, n: usize) -> bool {
    sat(a, 16usize.saturating_mul(n)) <= d.len() && (0..n).all(|i| u32_at(d, a + 16 * i) == Ok(0) && u32_at(d, a + 16 * i + 8) == Ok(0))
}

/// Variant B prefix: header words `0x00080001, W1, W2, 0x10, G, ptr`.
fn parse_prefix(d: &[u8]) -> Result<Prefix> {
    let (w1, w2, w3, g, ptr) = (u32_at(d, 4)?, u32_at(d, 8)?, u32_at(d, 12)?, u32_at(d, 16)?, u32_at(d, 20)?);
    let (w2s, gs) = (w2 as u64, g as u64);
    if w3 != 0x10 || ptr as u64 != 0x18 + 24 * w2s - 8 || w1 as u64 != ptr as u64 + 36 * gs || g == 0 {
        return err("prefix B", 4);
    }
    let mut records = Vec::new();
    for i in 0..w2 as usize {
        let q = 0x18 + 24 * i;
        let mut r = [0u32; 6];
        for (k, x) in r.iter_mut().enumerate() {
            *x = u32_at(d, q + 4 * k)?;
        }
        records.push(r);
    }
    let e = 0x18 + 24 * w2 as usize;
    let mut groups = Vec::new();
    for i in 0..g as usize {
        let q = e + 36 * i;
        let w: Vec<u32> = (0..9).map(|k| u32_at(d, q + 4 * k)).collect::<Result<_>>()?;
        groups.push(AuxGroup { buffer: w[0], c: w[1], m: w[2], size: [w[3], w[5], w[7]], off: [w[4], w[6], w[8]] });
    }
    let end = groups.iter().map(|x| x.off[2] as usize + x.size[2] as usize).max().unwrap_or(0);
    if end > d.len() {
        return err("prefix B stream", end);
    }
    Ok(Prefix { records, groups, stream_start: d.len() - end })
}

/// Auxiliary streams of one group (`stream` as for [`Model::meshes`]): rows of float16.
pub struct AuxStreams<'a> {
    /// 16 B per vertex: position xyz, 1, normal xyz, 0.
    pub pos_normal: &'a [u8],
    /// 8 B per vertex: 4 x float16, integers (bone indices).
    pub indices: &'a [u8],
    /// 8 B per vertex: 4 x float16, weights >= 0 summing to 1, or 0.
    pub weights: &'a [u8],
}

impl Prefix {
    pub fn aux<'a>(&self, stream: &'a [u8], g: &AuxGroup) -> Option<AuxStreams<'a>> {
        let s = |i: usize| stream.get(g.off[i] as usize..g.off[i] as usize + g.size[i] as usize);
        Some(AuxStreams { pos_normal: s(0)?, indices: s(1)?, weights: s(2)? })
    }
}

impl AuxStreams<'_> {
    pub fn rows(&self) -> usize {
        self.pos_normal.len() / 16
    }

    pub fn f16_row<const N: usize>(bytes: &[u8], i: usize) -> [f32; N] {
        let mut r = [0.0; N];
        for (k, x) in r.iter_mut().enumerate() {
            let o = (i * N + k) * 2;
            *x = f16_to_f32(u16::from_le_bytes([bytes[o], bytes[o + 1]]));
        }
        r
    }
}
