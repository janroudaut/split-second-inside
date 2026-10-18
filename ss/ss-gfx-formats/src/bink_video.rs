//! Bink 1 video decoder (revisions `h` and `i`, the shipped files are `i`): one packet to a YUV 4:2:0 frame, in pure Rust.
//!
//! Layout of a video packet (little-endian bit order, LSB first): `u32` skipped (revision `i`), then three planes
//! (Y, then the V, then the U plane), each starting with its nine bundles' Huffman trees and, per block row, the bundle
//! batches (block types, sub-block types, colours, patterns, motion x/y, intra and inter DC, runs), then the 8 x 8 blocks of
//! the row; every plane ends on a 32-bit boundary. Written from the public description of the format and checked
//! against an independent decoder's output on the shipped files (`tools/formats/bink_check.py`).
use crate::bink::{BinkHeader, VIDEO_ALPHA};
use crate::bink_tables::{INTER_QUANT, INTRA_QUANT, PATTERNS, SCAN, TREE_BITS, TREE_LENS};
use crate::reader::{err, FormatError};

const BLOCK_TYPES: usize = 0;
const SUB_BLOCK_TYPES: usize = 1;
const COLORS: usize = 2;
const PATTERN: usize = 3;
const X_OFF: usize = 4;
const Y_OFF: usize = 5;
const INTRA_DC: usize = 6;
const INTER_DC: usize = 7;
const RUN: usize = 8;
const NB_SRC: usize = 9;

const SKIP: u8 = 0;
const SCALED: u8 = 1;
const MOTION: u8 = 2;
const RUN_BLOCK: u8 = 3;
const RESIDUE: u8 = 4;
const INTRA: u8 = 5;
const FILL: u8 = 6;
const INTER: u8 = 7;
const PATTERN_BLOCK: u8 = 8;
const RAW: u8 = 9;

const RLE_LENS: [usize; 4] = [4, 8, 12, 32];
const DC_START_BITS: u32 = 11;

struct Bits<'a> {
    d: &'a [u8],
    pos: usize,
}

impl Bits<'_> {
    fn peek(&self, n: u32) -> u32 {
        let mut v = 0u64;
        let byte = self.pos >> 3;
        for i in 0..8 {
            v |= u64::from(self.d.get(byte + i).copied().unwrap_or(0)) << (8 * i);
        }
        ((v >> (self.pos & 7)) & ((1u64 << n) - 1)) as u32
    }

    fn get(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        let v = self.peek(n);
        self.pos += n as usize;
        v
    }

    fn bit(&mut self) -> bool {
        self.get(1) != 0
    }

    fn overrun(&self) -> bool {
        self.pos > self.d.len() * 8 + 64
    }

    fn align32(&mut self) {
        self.pos = (self.pos + 31) & !31;
    }
}

/// 9-bit lookup of one of the 16 shipped Huffman codes (codes are stored LSB first): `(symbol, length)`.
fn lookup(table: usize) -> [(u8, u8); 512] {
    let mut t = [(0u8, 0u8); 512];
    for s in 0..16 {
        let (len, code) = (u32::from(TREE_LENS[table][s]), usize::from(TREE_BITS[table][s]));
        for (x, e) in t.iter_mut().enumerate() {
            if x & ((1 << len) - 1) == code {
                *e = (s as u8, len as u8);
            }
        }
    }
    t
}

#[derive(Clone, Copy, Default)]
struct Tree {
    num: usize,
    syms: [u8; 16],
}

#[derive(Default)]
struct Bundle {
    len: u32,
    tree: Tree,
    data: Vec<i32>,
    cur_dec: Option<usize>,
    cur_ptr: usize,
}

pub struct Frame {
    pub width: usize,
    pub height: usize,
    /// Planes with a stride of 8 x blocks (luma) and 8 x chroma blocks.
    pub y: Vec<u8>,
    pub u: Vec<u8>,
    pub v: Vec<u8>,
    pub stride_y: usize,
    pub stride_c: usize,
}

impl Frame {
    /// BT.601 limited-range conversion to RGBA8 (opaque), cropped to the picture.
    pub fn to_rgba(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.width * self.height * 4);
        for y in 0..self.height {
            for x in 0..self.width {
                let l = (i32::from(self.y[y * self.stride_y + x]) - 16) * 298;
                let (u, v) = (i32::from(self.u[(y / 2) * self.stride_c + x / 2]) - 128, i32::from(self.v[(y / 2) * self.stride_c + x / 2]) - 128);
                let c = |t: i32| ((t + 128) >> 8).clamp(0, 255) as u8;
                out.extend_from_slice(&[c(l + 409 * v), c(l - 100 * u - 208 * v), c(l + 516 * u), 255]);
            }
        }
        out
    }
}

pub struct Decoder {
    width: usize,
    height: usize,
    revision: u8,
    trees: Vec<[(u8, u8); 512]>,
    bundles: [Bundle; NB_SRC],
    col_high: [Tree; 16],
    col_last: usize,
    cur: Frame,
    last: Option<Frame>,
}

fn blank(w: usize, h: usize) -> Frame {
    let (bw, bh) = ((w + 7) >> 3, (h + 7) >> 3);
    let (cw, ch) = (((w + 15) >> 4) * 8, ((h + 15) >> 4) * 8);
    Frame { width: w, height: h, y: vec![0; bw * 8 * bh * 8], u: vec![0; cw * ch], v: vec![0; cw * ch], stride_y: bw * 8, stride_c: cw }
}

fn log2(x: usize) -> u32 {
    usize::BITS - 1 - x.leading_zeros()
}

/// The reference decoder stores IDCT and residue sums into 8-bit samples without saturating.
fn wrap(v: i32) -> u8 {
    v as u8
}

impl Decoder {
    pub fn new(h: &BinkHeader) -> Result<Decoder, FormatError> {
        if !matches!(h.revision, b'h' | b'i') {
            return err(format!("bink: revision {} is not decoded", h.revision as char));
        }
        if h.video_flags & VIDEO_ALPHA != 0 {
            return err("bink: alpha plane is not decoded");
        }
        let (w, hh) = (h.width as usize, h.height as usize);
        Ok(Decoder {
            width: w,
            height: hh,
            revision: h.revision,
            trees: (0..16).map(lookup).collect(),
            bundles: Default::default(),
            col_high: [Tree::default(); 16],
            col_last: 0,
            cur: blank(w, hh),
            last: None,
        })
    }

    /// Decodes one video packet; the frame stays valid until the next call.
    pub fn decode(&mut self, packet: &[u8]) -> Result<&Frame, FormatError> {
        let mut b = Bits { d: packet, pos: 0 };
        if self.revision >= b'i' {
            b.get(32);
        }
        let prev = self.last.take().unwrap_or_else(|| blank(self.width, self.height));
        let mut cur = std::mem::replace(&mut self.cur, blank(0, 0));
        for plane in 0..3 {
            let idx = if plane == 0 || self.revision < b'h' { plane } else { plane ^ 3 };
            let (dst, src, stride, chroma) = match idx {
                0 => (&mut cur.y, &prev.y, cur.stride_y, false),
                1 => (&mut cur.u, &prev.u, cur.stride_c, true),
                _ => (&mut cur.v, &prev.v, cur.stride_c, true),
            };
            if let Err(e) = self.plane(&mut b, dst, src, stride, chroma) {
                self.cur = cur;
                self.last = Some(prev);
                return Err(e);
            }
            if b.overrun() {
                return err("bink: packet overrun");
            }
            if b.pos >= packet.len() * 8 {
                break;
            }
        }
        self.cur = prev;
        self.last = Some(cur);
        Ok(self.last.as_ref().unwrap())
    }

    fn read_tree(&self, b: &mut Bits) -> Tree {
        let mut t = Tree { num: b.get(4) as usize, syms: [0; 16] };
        if t.num == 0 {
            for (i, s) in t.syms.iter_mut().enumerate() {
                *s = i as u8;
            }
            return t;
        }
        if b.bit() {
            let mut len = b.get(3) as usize;
            let mut seen = [false; 16];
            for i in 0..=len {
                t.syms[i] = b.get(4) as u8;
                seen[usize::from(t.syms[i])] = true;
            }
            for (i, s) in seen.iter().enumerate() {
                if !s && len < 15 {
                    len += 1;
                    t.syms[len] = i as u8;
                }
            }
        } else {
            let len = b.get(2) as usize;
            let (mut a, mut c) = ([0u8; 16], [0u8; 16]);
            for (i, v) in a.iter_mut().enumerate() {
                *v = i as u8;
            }
            for i in 0..=len {
                let size = 1usize << i;
                let mut t0 = 0;
                while t0 < 16 {
                    merge(b, &mut c[t0..], &a[t0..], size);
                    t0 += size << 1;
                }
                std::mem::swap(&mut a, &mut c);
            }
            t.syms = a;
        }
        t
    }

    fn huff(&self, b: &mut Bits, t: &Tree) -> usize {
        let (s, l) = self.trees[t.num][b.peek(9) as usize];
        b.pos += l as usize;
        usize::from(t.syms[usize::from(s)])
    }

    fn read_bundle(&mut self, b: &mut Bits, n: usize) {
        if n == COLORS {
            for i in 0..16 {
                self.col_high[i] = self.read_tree(b);
            }
            self.col_last = 0;
        }
        if n != INTRA_DC && n != INTER_DC {
            self.bundles[n].tree = self.read_tree(b);
        }
        self.bundles[n].cur_dec = Some(0);
        self.bundles[n].cur_ptr = 0;
    }

    /// Start of a batch: how many values to decode, or `None` when the bundle has nothing to add.
    fn batch(&mut self, b: &mut Bits, n: usize) -> Option<usize> {
        let bu = &mut self.bundles[n];
        let dec = bu.cur_dec?;
        if dec > bu.cur_ptr {
            return None;
        }
        let t = b.get(bu.len) as usize;
        if t == 0 {
            bu.cur_dec = None;
            return None;
        }
        Some(t)
    }

    fn push(&mut self, n: usize, v: i32) -> Result<(), FormatError> {
        let bu = &mut self.bundles[n];
        let at = bu.cur_dec.unwrap_or(0);
        if at >= bu.data.len() {
            return err("bink: bundle overflow");
        }
        bu.data[at] = v;
        bu.cur_dec = Some(at + 1);
        Ok(())
    }

    fn fill(&mut self, n: usize, v: i32, count: usize) -> Result<(), FormatError> {
        for _ in 0..count {
            self.push(n, v)?;
        }
        Ok(())
    }

    fn get_value(&mut self, n: usize) -> Result<i32, FormatError> {
        let bu = &mut self.bundles[n];
        let v = *bu.data.get(bu.cur_ptr).ok_or_else(|| FormatError("bink: bundle underflow".into()))?;
        bu.cur_ptr += 1;
        Ok(v)
    }

    fn read_block_types(&mut self, b: &mut Bits, n: usize) -> Result<(), FormatError> {
        let Some(t) = self.batch(b, n) else { return Ok(()) };
        if b.bit() {
            let v = b.get(4) as i32;
            return self.fill(n, v, t);
        }
        let end = self.bundles[n].cur_dec.unwrap() + t;
        let mut last = 0;
        while self.bundles[n].cur_dec.unwrap() < end {
            let tree = self.bundles[n].tree;
            let v = self.huff(b, &tree);
            if v < 12 {
                last = v as i32;
                self.push(n, last)?;
            } else {
                let run = RLE_LENS[v - 12];
                if end - self.bundles[n].cur_dec.unwrap() < run {
                    return err("bink: block type run past the batch");
                }
                self.fill(n, last, run)?;
            }
            if b.overrun() {
                return err("bink: packet overrun");
            }
        }
        Ok(())
    }

    fn read_patterns(&mut self, b: &mut Bits) -> Result<(), FormatError> {
        let Some(t) = self.batch(b, PATTERN) else { return Ok(()) };
        let end = self.bundles[PATTERN].cur_dec.unwrap() + t;
        while self.bundles[PATTERN].cur_dec.unwrap() < end {
            let tree = self.bundles[PATTERN].tree;
            let lo = self.huff(b, &tree);
            let hi = self.huff(b, &tree);
            self.push(PATTERN, (lo | hi << 4) as i32)?;
            if b.overrun() {
                return err("bink: packet overrun");
            }
        }
        Ok(())
    }

    fn colour(&mut self, b: &mut Bits) -> i32 {
        let hi = self.col_high[self.col_last];
        self.col_last = self.huff(b, &hi);
        let tree = self.bundles[COLORS].tree;
        let lo = self.huff(b, &tree);
        let mut v = (self.col_last << 4 | lo) as i32;
        if self.revision < b'i' {
            let sign = i32::from(v as i8) >> 7;
            v = ((v & 0x7f) ^ sign) - sign + 0x80;
        }
        v
    }

    fn read_colors(&mut self, b: &mut Bits) -> Result<(), FormatError> {
        let Some(t) = self.batch(b, COLORS) else { return Ok(()) };
        if b.bit() {
            let v = self.colour(b);
            return self.fill(COLORS, v, t);
        }
        let end = self.bundles[COLORS].cur_dec.unwrap() + t;
        while self.bundles[COLORS].cur_dec.unwrap() < end {
            let v = self.colour(b);
            self.push(COLORS, v)?;
            if b.overrun() {
                return err("bink: packet overrun");
            }
        }
        Ok(())
    }

    fn read_motion(&mut self, b: &mut Bits, n: usize) -> Result<(), FormatError> {
        let Some(t) = self.batch(b, n) else { return Ok(()) };
        let signed = |v: i32, b: &mut Bits| if v != 0 && b.bit() { -v } else { v };
        if b.bit() {
            let v = b.get(4) as i32;
            let v = signed(v, b);
            return self.fill(n, v, t);
        }
        let end = self.bundles[n].cur_dec.unwrap() + t;
        loop {
            let tree = self.bundles[n].tree;
            let v = self.huff(b, &tree) as i32;
            let v = signed(v, b);
            self.push(n, v)?;
            if self.bundles[n].cur_dec.unwrap() >= end || b.overrun() {
                break;
            }
        }
        Ok(())
    }

    fn read_dcs(&mut self, b: &mut Bits, n: usize, has_sign: bool) -> Result<(), FormatError> {
        let Some(len) = self.batch(b, n) else { return Ok(()) };
        let mut v = b.get(DC_START_BITS - u32::from(has_sign)) as i32;
        if v != 0 && has_sign && b.bit() {
            v = -v;
        }
        self.push(n, v)?;
        let len = len - 1;
        let mut i = 0;
        while i < len {
            let len2 = (len - i).min(8);
            let bsize = b.get(4);
            for _ in 0..len2 {
                if bsize != 0 {
                    let mut v2 = b.get(bsize) as i32;
                    if v2 != 0 && b.bit() {
                        v2 = -v2;
                    }
                    v += v2;
                    if !(-32768..=32767).contains(&v) {
                        return err("bink: DC out of range");
                    }
                }
                self.push(n, v)?;
            }
            i += 8;
        }
        Ok(())
    }

    fn read_runs(&mut self, b: &mut Bits) -> Result<(), FormatError> {
        let Some(t) = self.batch(b, RUN) else { return Ok(()) };
        if b.bit() {
            let v = b.get(4) as i32;
            return self.fill(RUN, v, t);
        }
        for _ in 0..t {
            let tree = self.bundles[RUN].tree;
            let v = self.huff(b, &tree) as i32;
            self.push(RUN, v)?;
        }
        Ok(())
    }

    fn plane(&mut self, b: &mut Bits, dst: &mut [u8], prev: &[u8], stride: usize, chroma: bool) -> Result<(), FormatError> {
        let c = usize::from(chroma);
        let (bw, bh) = (if chroma { (self.width + 15) >> 4 } else { (self.width + 7) >> 3 }, if chroma { (self.height + 15) >> 4 } else { (self.height + 7) >> 3 });
        let width = ((self.width >> c).max(8) + 7) & !7;
        let lens = [
            log2((width >> 3) + 511) + 1,
            log2((width >> 4) + 511) + 1,
            log2(bw * 64 + 511) + 1,
            log2((bw << 3) + 511) + 1,
            log2((width >> 3) + 511) + 1,
            log2((width >> 3) + 511) + 1,
            log2((width >> 3) + 511) + 1,
            log2((width >> 3) + 511) + 1,
            log2(bw * 48 + 511) + 1,
        ];
        let blocks = ((self.width + 7) >> 3) * ((self.height + 7) >> 3);
        for (i, bu) in self.bundles.iter_mut().enumerate() {
            bu.len = lens[i];
            let cap = if i == INTRA_DC || i == INTER_DC { blocks * 32 } else { blocks * 64 };
            if bu.data.len() != cap {
                bu.data = vec![0; cap];
            }
        }
        for i in 0..NB_SRC {
            self.read_bundle(b, i);
        }
        let ref_end = ((bw - 1) + stride * (bh - 1)) * 8;
        let mut by = 0;
        while by < bh {
            self.read_block_types(b, BLOCK_TYPES)?;
            self.read_block_types(b, SUB_BLOCK_TYPES)?;
            self.read_colors(b)?;
            self.read_patterns(b)?;
            self.read_motion(b, X_OFF)?;
            self.read_motion(b, Y_OFF)?;
            self.read_dcs(b, INTRA_DC, false)?;
            self.read_dcs(b, INTER_DC, true)?;
            self.read_runs(b)?;
            let mut bx = 0;
            while bx < bw {
                let at = by * 8 * stride + bx * 8;
                let mut blk = self.get_value(BLOCK_TYPES)? as u8;
                if by & 1 == 1 && blk == SCALED {
                    bx += 2;
                    continue;
                }
                match blk {
                    SKIP => copy8(dst, at, prev, at, stride),
                    SCALED => {
                        let mut ub = [0u8; 64];
                        blk = self.get_value(SUB_BLOCK_TYPES)? as u8;
                        match blk {
                            RUN_BLOCK => self.run_block(b, &mut |p, v| ub[p] = v)?,
                            INTRA => {
                                let mut d = [0i32; 64];
                                d[0] = self.get_value(INTRA_DC)?;
                                read_dct(b, &mut d, &INTRA_QUANT, None)?;
                                idct(&mut d);
                                for (o, v) in ub.iter_mut().zip(d) {
                                    *o = wrap(v);
                                }
                            }
                            FILL => {
                                let v = self.get_value(COLORS)? as u8;
                                for y in 0..16 {
                                    dst[at + y * stride..at + y * stride + 16].fill(v);
                                }
                            }
                            PATTERN_BLOCK => {
                                let col = [self.get_value(COLORS)? as u8, self.get_value(COLORS)? as u8];
                                for j in 0..8 {
                                    let mut v = self.get_value(PATTERN)?;
                                    for i in 0..8 {
                                        ub[i + j * 8] = col[(v & 1) as usize];
                                        v >>= 1;
                                    }
                                }
                            }
                            RAW => {
                                for o in ub.iter_mut() {
                                    *o = self.get_value(COLORS)? as u8;
                                }
                            }
                            _ => return err("bink: bad sub-block type"),
                        }
                        if blk != FILL {
                            for y in 0..8 {
                                for x in 0..8 {
                                    let v = ub[y * 8 + x];
                                    let o = at + 2 * y * stride + 2 * x;
                                    dst[o] = v;
                                    dst[o + 1] = v;
                                    dst[o + stride] = v;
                                    dst[o + stride + 1] = v;
                                }
                            }
                        }
                        bx += 1;
                    }
                    MOTION | RESIDUE | INTER => {
                        let xoff = self.get_value(X_OFF)?;
                        let yoff = self.get_value(Y_OFF)?;
                        let r = at as isize + xoff as isize + yoff as isize * stride as isize;
                        if r < 0 || r as usize > ref_end {
                            return err("bink: motion vector outside the picture");
                        }
                        copy8(dst, at, prev, r as usize, stride);
                        if blk == RESIDUE {
                            let mut block = [0i32; 64];
                            let masks = b.get(7) as i32;
                            read_residue(b, &mut block, masks);
                            for y in 0..8 {
                                for x in 0..8 {
                                    let o = at + y * stride + x;
                                    dst[o] = wrap(i32::from(dst[o]) + block[y * 8 + x]);
                                }
                            }
                        } else if blk == INTER {
                            let mut d = [0i32; 64];
                            d[0] = self.get_value(INTER_DC)?;
                            read_dct(b, &mut d, &INTER_QUANT, None)?;
                            idct(&mut d);
                            for y in 0..8 {
                                for x in 0..8 {
                                    let o = at + y * stride + x;
                                    dst[o] = wrap(i32::from(dst[o]) + d[y * 8 + x]);
                                }
                            }
                        }
                    }
                    RUN_BLOCK => self.run_block(b, &mut |p, v| dst[at + (p & 7) + (p >> 3) * stride] = v)?,
                    INTRA => {
                        let mut d = [0i32; 64];
                        d[0] = self.get_value(INTRA_DC)?;
                        read_dct(b, &mut d, &INTRA_QUANT, None)?;
                        idct(&mut d);
                        for y in 0..8 {
                            for x in 0..8 {
                                dst[at + y * stride + x] = wrap(d[y * 8 + x]);
                            }
                        }
                    }
                    FILL => {
                        let v = self.get_value(COLORS)? as u8;
                        for y in 0..8 {
                            dst[at + y * stride..at + y * stride + 8].fill(v);
                        }
                    }
                    PATTERN_BLOCK => {
                        let col = [self.get_value(COLORS)? as u8, self.get_value(COLORS)? as u8];
                        for i in 0..8 {
                            let mut v = self.get_value(PATTERN)?;
                            for j in 0..8 {
                                dst[at + i * stride + j] = col[(v & 1) as usize];
                                v >>= 1;
                            }
                        }
                    }
                    RAW => {
                        for i in 0..8 {
                            for j in 0..8 {
                                dst[at + i * stride + j] = self.get_value(COLORS)? as u8;
                            }
                        }
                    }
                    _ => return err("bink: bad block type"),
                }
                bx += 1;
            }
            if b.overrun() {
                return err("bink: packet overrun");
            }
            by += 1;
        }
        b.align32();
        Ok(())
    }

    /// A run block: a pattern chooses the order of the 64 pixels, runs are one colour or one colour each.
    fn run_block(&mut self, b: &mut Bits, put: &mut dyn FnMut(usize, u8)) -> Result<(), FormatError> {
        let scan = &PATTERNS[b.get(4) as usize];
        let (mut i, mut s) = (0usize, 0usize);
        loop {
            let run = self.get_value(RUN)? as usize + 1;
            i += run;
            if i > 64 {
                return err("bink: run block overflow");
            }
            if b.bit() {
                let v = self.get_value(COLORS)? as u8;
                for _ in 0..run {
                    put(usize::from(scan[s]), v);
                    s += 1;
                }
            } else {
                for _ in 0..run {
                    let v = self.get_value(COLORS)? as u8;
                    put(usize::from(scan[s]), v);
                    s += 1;
                }
            }
            if i >= 63 {
                break;
            }
        }
        if i == 63 {
            let v = self.get_value(COLORS)? as u8;
            put(usize::from(scan[s]), v);
        }
        Ok(())
    }
}

fn copy8(dst: &mut [u8], at: usize, src: &[u8], from: usize, stride: usize) {
    for y in 0..8 {
        dst[at + y * stride..at + y * stride + 8].copy_from_slice(&src[from + y * stride..from + y * stride + 8]);
    }
}

fn merge(b: &mut Bits, dst: &mut [u8], src: &[u8], size: usize) {
    let (mut s1, mut s2, mut n1, mut n2, mut o) = (0, size, size, size, 0);
    while n1 > 0 && n2 > 0 {
        if !b.bit() {
            dst[o] = src[s1];
            s1 += 1;
            n1 -= 1;
        } else {
            dst[o] = src[s2];
            s2 += 1;
            n2 -= 1;
        }
        o += 1;
    }
    while n1 > 0 {
        dst[o] = src[s1];
        o += 1;
        s1 += 1;
        n1 -= 1;
    }
    while n2 > 0 {
        dst[o] = src[s2];
        o += 1;
        s2 += 1;
        n2 -= 1;
    }
}

/// The coefficient-significance lists shared by the DCT and residue readers (bit-plane coding with 4-coefficient groups).
struct Lists {
    coef: [usize; 128],
    mode: [u8; 128],
    start: usize,
    end: usize,
}

impl Lists {
    fn new(extra: &[(usize, u8)]) -> Lists {
        let mut l = Lists { coef: [0; 128], mode: [0; 128], start: 64, end: 64 };
        for &(c, m) in extra {
            l.coef[l.end] = c;
            l.mode[l.end] = m;
            l.end += 1;
        }
        l
    }
}

fn signed_bits(b: &mut Bits, bits: i32, mask: i32) -> i32 {
    if bits == 0 {
        1 - (i32::from(b.bit()) << 1)
    } else {
        let t = b.get(bits as u32) as i32 | mask;
        if b.bit() { -t } else { t }
    }
}

fn read_dct(b: &mut Bits, block: &mut [i32; 64], quant: &[[i32; 64]; 16], q: Option<usize>) -> Result<(), FormatError> {
    let mut l = Lists::new(&[(4, 0), (24, 0), (44, 0), (1, 3), (2, 3), (3, 3)]);
    let mut idx = [0usize; 64];
    let mut count = 0;
    let mut bits = b.get(4) as i32 - 1;
    let mut mask = if bits >= 0 { 1 << bits } else { 0 };
    while bits >= 0 {
        let mut pos = l.start;
        while pos < l.end {
            if (l.mode[pos] == 0 && l.coef[pos] == 0) || !b.bit() {
                pos += 1;
                continue;
            }
            let (mut cc, mode) = (l.coef[pos], l.mode[pos]);
            match mode {
                0 | 2 => {
                    if mode == 0 {
                        l.coef[pos] = cc + 4;
                        l.mode[pos] = 1;
                    } else {
                        l.coef[pos] = 0;
                        l.mode[pos] = 0;
                        pos += 1;
                    }
                    for _ in 0..4 {
                        if b.bit() {
                            l.start -= 1;
                            l.coef[l.start] = cc;
                            l.mode[l.start] = 3;
                        } else {
                            let t = signed_bits(b, bits, mask);
                            block[usize::from(SCAN[cc])] = t;
                            idx[count] = cc;
                            count += 1;
                        }
                        cc += 1;
                    }
                }
                1 => {
                    l.mode[pos] = 2;
                    for _ in 0..3 {
                        cc += 4;
                        l.coef[l.end] = cc;
                        l.mode[l.end] = 2;
                        l.end += 1;
                    }
                }
                _ => {
                    let t = signed_bits(b, bits, mask);
                    block[usize::from(SCAN[cc])] = t;
                    idx[count] = cc;
                    count += 1;
                    l.coef[pos] = 0;
                    l.mode[pos] = 0;
                    pos += 1;
                }
            }
            if l.start == 0 || l.end >= 126 || b.overrun() {
                return err("bink: coefficient list overflow");
            }
        }
        bits -= 1;
        mask >>= 1;
    }
    let qi = q.unwrap_or_else(|| b.get(4) as usize);
    let qm = &quant[qi];
    block[0] = ((i64::from(block[0]) * i64::from(qm[0])) >> 11) as i32;
    for &i in &idx[..count] {
        let p = usize::from(SCAN[i]);
        block[p] = ((i64::from(block[p]) * i64::from(qm[i])) >> 11) as i32;
    }
    Ok(())
}

fn read_residue(b: &mut Bits, block: &mut [i32; 64], mut masks: i32) {
    let mut l = Lists::new(&[(4, 0), (24, 0), (44, 0), (0, 2)]);
    let mut nz = [0usize; 64];
    let mut nzc = 0;
    let mut mask = 1i32 << b.get(3);
    while mask != 0 {
        for &p in &nz[..nzc] {
            if !b.bit() {
                continue;
            }
            if block[p] < 0 {
                block[p] -= mask;
            } else {
                block[p] += mask;
            }
            masks -= 1;
            if masks < 0 {
                return;
            }
        }
        let mut pos = l.start;
        while pos < l.end {
            if (l.coef[pos] == 0 && l.mode[pos] == 0) || !b.bit() {
                pos += 1;
                continue;
            }
            let (mut cc, mode) = (l.coef[pos], l.mode[pos]);
            match mode {
                0 | 2 => {
                    if mode == 0 {
                        l.coef[pos] = cc + 4;
                        l.mode[pos] = 1;
                    } else {
                        l.coef[pos] = 0;
                        l.mode[pos] = 0;
                        pos += 1;
                    }
                    for _ in 0..4 {
                        if b.bit() {
                            l.start -= 1;
                            l.coef[l.start] = cc;
                            l.mode[l.start] = 3;
                        } else {
                            let p = usize::from(SCAN[cc]);
                            nz[nzc] = p;
                            nzc += 1;
                            block[p] = if b.bit() { -mask } else { mask };
                            masks -= 1;
                            if masks < 0 {
                                return;
                            }
                        }
                        cc += 1;
                    }
                }
                1 => {
                    l.mode[pos] = 2;
                    for _ in 0..3 {
                        cc += 4;
                        l.coef[l.end] = cc;
                        l.mode[l.end] = 2;
                        l.end += 1;
                    }
                }
                _ => {
                    let p = usize::from(SCAN[cc]);
                    nz[nzc] = p;
                    nzc += 1;
                    block[p] = if b.bit() { -mask } else { mask };
                    l.coef[pos] = 0;
                    l.mode[pos] = 0;
                    pos += 1;
                    masks -= 1;
                    if masks < 0 {
                        return;
                    }
                }
            }
            if l.start == 0 || l.end >= 126 || b.overrun() {
                return;
            }
        }
        mask >>= 1;
    }
}

const A1: i64 = 2896;
const A2: i64 = 2217;
const A3: i64 = 3784;
const A4: i64 = -5352;

fn transform(s: [i64; 8]) -> [i64; 8] {
    let a0 = s[0] + s[4];
    let a1 = s[0] - s[4];
    let a2 = s[2] + s[6];
    let a3 = (A1 * (s[2] - s[6])) >> 11;
    let a4 = s[5] + s[3];
    let a5 = s[5] - s[3];
    let a6 = s[1] + s[7];
    let a7 = s[1] - s[7];
    let b0 = a4 + a6;
    let b1 = (A3 * (a5 + a7)) >> 11;
    let b2 = ((A4 * a5) >> 11) - b0 + b1;
    let b3 = ((A1 * (a6 - a4)) >> 11) - b2;
    let b4 = ((A2 * a7) >> 11) + b3 - b1;
    [a0 + a2 + b0, a1 + a3 - a2 + b2, a1 - a3 + a2 + b3, a0 - a2 - b4, a0 - a2 + b4, a1 - a3 + a2 - b3, a1 + a3 - a2 - b2, a0 + a2 - b0]
}

fn idct(block: &mut [i32; 64]) {
    let mut tmp = [0i64; 64];
    for c in 0..8 {
        let col: [i64; 8] = std::array::from_fn(|r| i64::from(block[r * 8 + c]));
        let out = if col[1..].iter().all(|&v| v == 0) { [col[0]; 8] } else { transform(col) };
        for r in 0..8 {
            tmp[r * 8 + c] = out[r];
        }
    }
    for r in 0..8 {
        let out = transform(std::array::from_fn(|c| tmp[r * 8 + c]));
        for c in 0..8 {
            block[r * 8 + c] = ((out[c] + 0x7f) >> 8) as i32;
        }
    }
}
