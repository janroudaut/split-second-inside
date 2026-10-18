//! One GFx movie: the VM, its shapes and fonts, and the rasteriser that draws the VM's display list.
use std::collections::HashMap;
use std::rc::Rc;

use ss_gfx_formats::shape::{FillStyle, GradientStop};
use ss_gfx_formats::{EditText, GfxFile, Matrix, Rgba, Tag};
use ss_gfx_vm::{Node, NodeKind, Recorder, Vm};

use crate::filter;
use crate::raster::{Acc, Canvas, IDENT, Mat, P, apply, invert, mul, quad};
use crate::shape::{Group, Seg, glyph, prepare};

const EM: f32 = 20480.0;

pub struct FontData {
    pub name: String,
    codes: HashMap<u16, usize>,
    glyphs: Vec<Vec<Seg>>,
    advances: Vec<f32>,
    ascent: f32,
    descent: f32,
}

impl FontData {
    fn new(f: &ss_gfx_formats::Font3) -> FontData {
        let l = f.layout.as_ref();
        FontData {
            name: f.name.trim_end_matches('\0').to_string(),
            codes: f.codes.iter().enumerate().map(|(i, c)| (*c, i)).collect(),
            glyphs: f.glyphs.iter().map(|g| glyph(g)).collect(),
            advances: l.map_or_else(Vec::new, |l| l.advances.iter().map(|a| *a as f32).collect()),
            ascent: l.map_or(0.8 * EM, |l| l.ascent as f32),
            descent: l.map_or(0.2 * EM, |l| l.descent as f32),
        }
    }

    fn advance(&self, c: char) -> f32 {
        self.codes
            .get(&(c as u16))
            .and_then(|&i| self.advances.get(i))
            .copied()
            .unwrap_or(0.5 * EM)
    }
}

/// The fonts of `gfxfontlib.gfx`, by export name (`$HudFontB`).
#[derive(Default)]
pub struct FontLib(HashMap<String, Rc<FontData>>);

impl FontLib {
    pub fn new(lib: &GfxFile) -> FontLib {
        let by_id: HashMap<u16, Rc<FontData>> = lib
            .fonts()
            .map(|f| (f.id, Rc::new(FontData::new(f))))
            .collect();
        FontLib(
            lib.exports()
                .filter_map(|(id, n)| by_id.get(id).map(|f| (n.clone(), f.clone())))
                .collect(),
        )
    }
}

impl FontLib {
    /// Draws one line of `text` in the library font `name` (export name, e.g. `$HudFontB`) with its top-left corner at `(x, y)`,
    /// `size` pixels high; returns the advance width. Missing glyphs are skipped.
    pub fn draw_text(&self, canvas: &mut Canvas, name: &str, text: &str, (x, y): (f32, f32), size: f32, color: [f32; 4]) -> f32 {
        let Some(font) = self.0.get(name) else { return 0.0 };
        let k = size / EM;
        let mut segs: Vec<Seg> = Vec::new();
        let mut pen = x;
        for c in text.chars() {
            if let Some(&gi) = font.codes.get(&(c as u16)) {
                let gm: Mat = [k, 0.0, 0.0, k, pen, y + font.ascent * k];
                for s in &font.glyphs[gi] {
                    segs.push(match *s {
                        Seg::L(a, b) => Seg::L(apply(&gm, a), apply(&gm, b)),
                        Seg::Q(a, c, b) => Seg::Q(apply(&gm, a), apply(&gm, c), apply(&gm, b)),
                    });
                }
            }
            pen += font.advance(c) * k;
        }
        let n = Node {
            kind: NodeKind::Draw(Vec::new()),
            m: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            mul: [1.0; 4],
            add: [0.0; 3],
            blend: 1,
            masks: Vec::new(),
            mask_def: None,
            filters: Vec::new(),
        };
        fill(canvas, &segs, &[1.0, 0.0, 0.0, 1.0, 0.0, 0.0], &Paint::Solid(color), &n, &[]);
        pen - x
    }

    /// Advance width of `text` at `size` pixels.
    pub fn text_width(&self, name: &str, text: &str, size: f32) -> f32 {
        self.0.get(name).map_or(0.0, |f| text.chars().map(|c| f.advance(c) * size / EM).sum())
    }

    pub fn names(&self) -> Vec<&str> {
        let mut v: Vec<&str> = self.0.keys().map(String::as_str).collect();
        v.sort_unstable();
        v
    }
}

#[derive(Clone, Copy, Default)]
pub struct Options {
    /// Flat colour (straight RGBA) for bitmap fills, whose pixels are not available; `None` leaves them undrawn.
    pub bitmap_placeholder: Option<[f32; 4]>,
}

#[derive(Default, Debug, Clone, PartialEq)]
pub struct Stats {
    pub bitmap_fills: usize,
    pub missing_glyphs: usize,
    pub nodes: usize,
}

/// Straight-alpha RGBA8 bitmap for movie bitmap fills.
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub w: usize,
    pub h: usize,
    pub rgba: Vec<u8>,
}

impl Image {
    fn texel(&self, x: i64, y: i64, repeat: bool) -> [f32; 4] {
        let (w, h) = (self.w as i64, self.h as i64);
        let (x, y) = if repeat { (x.rem_euclid(w), y.rem_euclid(h)) } else { (x.clamp(0, w - 1), y.clamp(0, h - 1)) };
        let i = (y as usize * self.w + x as usize) * 4;
        [0, 1, 2, 3].map(|k| self.rgba[i + k] as f32 / 255.0)
    }

    /// Samples at bitmap-pixel coordinates (pixel centres at half integers).
    fn sample(&self, u: f32, v: f32, repeat: bool, smooth: bool) -> [f32; 4] {
        if !smooth {
            return self.texel(u.floor() as i64, v.floor() as i64, repeat);
        }
        let (u, v) = (u - 0.5, v - 0.5);
        let (x0, y0) = (u.floor(), v.floor());
        let (fx, fy) = (u - x0, v - y0);
        let (x0, y0) = (x0 as i64, y0 as i64);
        let t = [self.texel(x0, y0, repeat), self.texel(x0 + 1, y0, repeat), self.texel(x0, y0 + 1, repeat), self.texel(x0 + 1, y0 + 1, repeat)];
        [0, 1, 2, 3].map(|k| (t[0][k] * (1.0 - fx) + t[1][k] * fx) * (1.0 - fy) + (t[2][k] * (1.0 - fx) + t[3][k] * fx) * fy)
    }
}

enum Paint {
    Solid([f32; 4]),
    Bitmap {
        inv: Mat,
        img: Rc<Image>,
        repeat: bool,
        smooth: bool,
    },
    Gradient {
        inv: Mat,
        radial: bool,
        stops: Vec<GradientStop>,
    },
}

pub struct Movie {
    pub vm: Vm<Recorder>,
    shapes: HashMap<u16, Vec<Group>>,
    texts: HashMap<u16, EditText>,
    bounds: HashMap<u16, [f32; 4]>,
    fonts: HashMap<u16, Rc<FontData>>,
    pub stage: (f32, f32),
    ext: Vec<(u16, String, u16, u16)>,
    localizer: Option<Rc<dyn Fn(&str) -> Option<String>>>,
    bitmaps: HashMap<u16, Rc<Image>>,
    fps: f64,
    accum: f64,
}

fn stem(file: &str) -> String {
    let f = file.rsplit(['/', '\\']).next().unwrap_or(file);
    f.rsplit_once('.').map_or(f, |(s, _)| s).to_string()
}

fn mat(m: &Matrix) -> Mat {
    let (a, d) = m.scale.unwrap_or((1.0, 1.0));
    let (b, c) = m.rotate_skew.unwrap_or((0.0, 0.0));
    [a, b, c, d, m.translate.0 as f32, m.translate.1 as f32]
}

fn rect(r: &ss_gfx_formats::Rect) -> [f32; 4] {
    [
        r.xmin as f32 / 20.0,
        r.ymin as f32 / 20.0,
        r.xmax as f32 / 20.0,
        r.ymax as f32 / 20.0,
    ]
}

fn rgba(c: &Rgba) -> [f32; 4] {
    [
        c.r as f32 / 255.0,
        c.g as f32 / 255.0,
        c.b as f32 / 255.0,
        c.a as f32 / 255.0,
    ]
}

impl Movie {
    pub fn new(file: &GfxFile, lib: &FontLib) -> Movie {
        let mut shapes = HashMap::new();
        let mut texts = HashMap::new();
        let mut bounds = HashMap::new();
        let mut fonts: HashMap<u16, Rc<FontData>> = file
            .fonts()
            .map(|f| (f.id, Rc::new(FontData::new(f))))
            .collect();
        file.walk(&mut |t| match t {
            Tag::DefineShape(s) => {
                shapes.insert(s.id, prepare(&s.shape));
                bounds.insert(s.id, rect(&s.bounds));
            }
            Tag::DefineEditText(e) => {
                texts.insert(e.id, e.clone());
                bounds.insert(e.id, rect(&e.bounds));
            }
            _ => {}
        });
        for (_, id, name) in file.imports() {
            if let Some(f) = lib.0.get(name) {
                fonts.insert(id, f.clone());
            }
        }
        let mut vm = Vm::new(Recorder::default());
        let measure: HashMap<u16, Rc<FontData>> = fonts.clone();
        vm.host.metrics = ss_gfx_vm::Metrics(Some(Rc::new(move |font, size, text| {
            let Some(f) = measure.get(&font) else { return (0.0, 0.0) };
            let k = size as f32 / EM;
            let lines: Vec<&str> = text.split(['\r', '\n']).collect();
            let w = lines.iter().map(|l| l.chars().map(|c| f.advance(c) * k).sum::<f32>()).fold(0.0, f32::max);
            (w as f64, (lines.len() as f32 * (f.ascent + f.descent) * k) as f64)
        })));
        vm.load(file);
        let r = file.frame_size;
        Movie {
            vm,
            shapes,
            texts,
            bounds,
            fonts,
            stage: (
                (r.xmax - r.xmin) as f32 / 20.0,
                (r.ymax - r.ymin) as f32 / 20.0,
            ),
            fps: file.frame_rate as f64,
            accum: 0.0,
            ext: file.external_images().map(|e| (e.id, e.file_name.clone(), e.width, e.height)).collect(),
            bitmaps: HashMap::new(),
            localizer: None,
        }
    }

    /// Replaces any text that is a `TEXT_...` key at draw time (the engine's translator does the same on static text).
    pub fn set_localizer(&mut self, f: impl Fn(&str) -> Option<String> + 'static) {
        self.localizer = Some(Rc::new(f));
    }

    /// Names (file stems, without `.tga`) of the movie's external images.
    pub fn external_stems(&self) -> Vec<String> {
        self.ext.iter().map(|e| stem(&e.1)).collect()
    }

    /// Resolves the external images through `lookup(stem)`; returns how many were found.
    pub fn attach_bitmaps(&mut self, mut lookup: impl FnMut(&str) -> Option<Image>) -> usize {
        for (id, file, _, _) in &self.ext {
            if let Some(img) = lookup(&stem(file)) {
                self.bitmaps.insert(*id, Rc::new(img));
            }
        }
        self.bitmaps.len()
    }

    /// Advances the movie by `dt` seconds at its own frame rate; returns the ticks run.
    pub fn advance(&mut self, dt: f64) -> u32 {
        self.accum += dt;
        let step = 1.0 / self.fps.max(1.0);
        let mut n = 0;
        while self.accum >= step {
            self.accum -= step;
            self.vm.tick();
            n += 1;
        }
        n
    }

    /// Draws the display list. `view` maps movie pixels to canvas pixels.
    pub fn render(&self, canvas: &mut Canvas, view: &Mat, opt: &Options) -> Stats {
        let nodes = self.vm.render_nodes();
        let mut stats = Stats {
            nodes: nodes.len(),
            ..Stats::default()
        };
        let mut masks: HashMap<u32, Vec<f32>> = HashMap::new();
        for n in &nodes {
            let m = mul(view, &n.m);
            if let Some(g) = n.mask_def {
                let buf = masks
                    .entry(g)
                    .or_insert_with(|| vec![0.0; canvas.w * canvas.h]);
                for segs in self.node_outlines(n) {
                    if let Some((x0, y0, w, h, cov)) = raster(canvas, &segs.0, &mul(&m, &segs.1)) {
                        for y in 0..h {
                            for x in 0..w {
                                let i = (y0 as usize + y) * canvas.w + x0 as usize + x;
                                buf[i] = buf[i].max(cov[y * w + x]);
                            }
                        }
                    }
                }
                continue;
            }
            if n.mul[3] <= 0.0 {
                continue;
            }
            let mks: Vec<&Vec<f32>> = n.masks.iter().filter_map(|g| masks.get(g)).collect();
            let leaf_id = match &n.kind {
                NodeKind::Shape(id) => Some(*id),
                NodeKind::Text { char_id, .. } => Some(*char_id),
                NodeKind::Draw(_) => None,
            };
            match leaf_id.and_then(|id| self.bounds.get(&id)) {
                Some(b) if !n.filters.is_empty() => {
                    self.draw_filtered(canvas, n, &m, b, &mks, opt, &mut stats)
                }
                _ => self.draw_node(canvas, n, &m, &mks, opt, &mut stats),
            }
        }
        stats
    }

    fn draw_node(
        &self,
        canvas: &mut Canvas,
        n: &Node,
        m: &Mat,
        mks: &[&Vec<f32>],
        opt: &Options,
        stats: &mut Stats,
    ) {
        match &n.kind {
            NodeKind::Shape(id) => {
                if let Some(groups) = self.shapes.get(id) {
                    for g in groups {
                        self.draw_group(canvas, g, m, n, mks, opt, stats);
                    }
                }
            }
            NodeKind::Text { char_id, text } => {
                self.draw_text(canvas, *char_id, text, m, n, mks, stats)
            }
            NodeKind::Draw(ops) => draw_api(canvas, ops, m, n, mks),
        }
    }

    /// Draws the node on a private canvas, filters it, then blends it with the node's blend mode and masks.
    #[allow(clippy::too_many_arguments)]
    fn draw_filtered(
        &self,
        canvas: &mut Canvas,
        n: &Node,
        m: &Mat,
        b: &[f32; 4],
        mks: &[&Vec<f32>],
        opt: &Options,
        stats: &mut Stats,
    ) {
        let sc = (m[0] * m[3] - m[1] * m[2]).abs().sqrt();
        let pad = filter::margin(&n.filters) * sc;
        let pts = [(b[0], b[1]), (b[2], b[1]), (b[0], b[3]), (b[2], b[3])].map(|p| apply(m, p));
        let lo = pts
            .iter()
            .fold((f32::MAX, f32::MAX), |a, p| (a.0.min(p.0), a.1.min(p.1)));
        let hi = pts
            .iter()
            .fold((f32::MIN, f32::MIN), |a, p| (a.0.max(p.0), a.1.max(p.1)));
        let (x0, y0) = (
            ((lo.0 - pad).floor() as i32).max(0),
            ((lo.1 - pad).floor() as i32).max(0),
        );
        let (x1, y1) = (
            ((hi.0 + pad).ceil() as i32).min(canvas.w as i32),
            ((hi.1 + pad).ceil() as i32).min(canvas.h as i32),
        );
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);
        let mut tmp = Canvas::new(w, h);
        let mut inner = n.clone();
        inner.blend = 0;
        inner.mul[3] = 1.0;
        inner.filters.clear();
        let tm = mul(&[1.0, 0.0, 0.0, 1.0, -(x0 as f32), -(y0 as f32)], m);
        self.draw_node(&mut tmp, &inner, &tm, &[], opt, stats);
        filter::apply(&mut tmp.over, w, h, &n.filters, sc);
        for y in 0..h {
            for x in 0..w {
                let p = tmp.over[y * w + x];
                if p[3] <= 0.002 {
                    continue;
                }
                let i = (y0 as usize + y) * canvas.w + x0 as usize + x;
                let mut a = p[3] * n.mul[3];
                for mk in mks {
                    a *= mk[i];
                }
                canvas.put(i, [p[0] / p[3], p[1] / p[3], p[2] / p[3]], a, n.blend);
            }
        }
    }

    fn node_outlines(&self, n: &Node) -> Vec<(Vec<Seg>, Mat)> {
        let s = 1.0 / 20.0;
        match &n.kind {
            NodeKind::Shape(id) => self
                .shapes
                .get(id)
                .map(|gs| {
                    gs.iter()
                        .flat_map(|g| {
                            g.fill_segs
                                .iter()
                                .map(|v| (v.clone(), [s, 0.0, 0.0, s, 0.0, 0.0]))
                        })
                        .collect()
                })
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_group(
        &self,
        canvas: &mut Canvas,
        g: &Group,
        m: &Mat,
        n: &Node,
        masks: &[&Vec<f32>],
        opt: &Options,
        stats: &mut Stats,
    ) {
        let tw = mul(m, &[1.0 / 20.0, 0.0, 0.0, 1.0 / 20.0, 0.0, 0.0]);
        for (i, segs) in g.fill_segs.iter().enumerate() {
            if segs.is_empty() {
                continue;
            }
            let paint = match &g.fills[i] {
                FillStyle::Solid(c) => Paint::Solid(rgba(c)),
                FillStyle::LinearGradient { matrix, stops }
                | FillStyle::RadialGradient { matrix, stops }
                | FillStyle::FocalGradient { matrix, stops, .. } => {
                    let radial = !matches!(g.fills[i], FillStyle::LinearGradient { .. });
                    match invert(&mul(&tw, &mat(matrix))) {
                        Some(inv) => Paint::Gradient {
                            inv,
                            radial,
                            stops: stops.clone(),
                        },
                        None => continue,
                    }
                }
                FillStyle::Bitmap { bitmap_id, matrix, repeating, smoothed } => {
                    stats.bitmap_fills += 1;
                    match (self.bitmaps.get(bitmap_id), invert(&mul(&tw, &mat(matrix)))) {
                        (Some(img), Some(inv)) => Paint::Bitmap { inv, img: img.clone(), repeat: *repeating, smooth: *smoothed },
                        _ => match opt.bitmap_placeholder {
                            Some(c) => Paint::Solid(c),
                            None => continue,
                        },
                    }
                }
            };
            fill(canvas, segs, &tw, &paint, n, masks);
        }
        for (i, segs) in g.line_segs.iter().enumerate() {
            if segs.is_empty() {
                continue;
            }
            let ls = &g.lines[i];
            let c = ls
                .fill
                .as_ref()
                .map_or_else(|| rgba(&ls.color), |_| [1.0, 1.0, 1.0, 1.0]);
            let scale = (tw[0] * tw[3] - tw[1] * tw[2]).abs().sqrt() * 20.0;
            let hw = (ls.width as f32 / 20.0 * scale * 0.5).max(0.5);
            stroke(canvas, segs, &tw, hw, &Paint::Solid(c), n, masks);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_text(
        &self,
        canvas: &mut Canvas,
        id: u16,
        text: &str,
        m: &Mat,
        n: &Node,
        masks: &[&Vec<f32>],
        stats: &mut Stats,
    ) {
        let Some(t) = self.texts.get(&id) else { return };
        let localized;
        let text = match &self.localizer {
            Some(f) if text.trim_start().get(..5).is_some_and(|p| p.eq_ignore_ascii_case("text_")) => {
                localized = f(text.trim()).unwrap_or_else(|| text.to_string());
                localized.as_str()
            }
            _ => text,
        };
        let Some(font) = t.font_id.and_then(|f| self.fonts.get(&f)) else {
            if !text.is_empty() {
                stats.missing_glyphs += text.chars().count();
            }
            return;
        };
        let size = t.font_height.unwrap_or(240) as f32 / 20.0;
        let k = size / EM;
        let (align, lm, rm, indent, leading) = t.layout.map_or((0, 0, 0, 0, 0), |l| l);
        let (bx, by) = (t.bounds.xmin as f32 / 20.0, t.bounds.ymin as f32 / 20.0);
        let avail = (t.bounds.xmax - t.bounds.xmin) as f32 / 20.0 - 4.0 - (lm + rm) as f32 / 20.0;
        let wrap = t.flags.0 & 0x40 != 0;
        let line_h = (font.ascent + font.descent) * k + leading as f32 / 20.0;
        let color = t.color.as_ref().map_or([0.0, 0.0, 0.0, 1.0], rgba);
        let mut lines: Vec<String> = Vec::new();
        for para in text.split(['\r', '\n']) {
            if !wrap {
                lines.push(para.to_string());
                continue;
            }
            let mut cur = String::new();
            for word in para.split_inclusive(' ') {
                let w: f32 = (cur.clone() + word)
                    .chars()
                    .map(|c| font.advance(c) * k)
                    .sum();
                if w > avail && !cur.is_empty() {
                    lines.push(std::mem::take(&mut cur));
                }
                cur.push_str(word);
            }
            lines.push(cur);
        }
        let mut segs: Vec<Seg> = Vec::new();
        for (li, line) in lines.iter().enumerate() {
            let width: f32 = line.chars().map(|c| font.advance(c) * k).sum();
            let x0 = bx
                + 2.0
                + lm as f32 / 20.0
                + indent as f32 / 20.0 * (li == 0) as u32 as f32
                + match align {
                    1 => avail - width,
                    2 => (avail - width) / 2.0,
                    _ => 0.0,
                };
            let base = by + 2.0 + font.ascent * k + li as f32 * line_h;
            let mut x = x0;
            for c in line.chars() {
                if let Some(&gi) = font.codes.get(&(c as u16)) {
                    let gm: Mat = [k, 0.0, 0.0, k, x, base];
                    for s in &font.glyphs[gi] {
                        segs.push(match *s {
                            Seg::L(a, b) => Seg::L(apply(&gm, a), apply(&gm, b)),
                            Seg::Q(a, c, b) => Seg::Q(apply(&gm, a), apply(&gm, c), apply(&gm, b)),
                        });
                    }
                } else if c != ' ' {
                    stats.missing_glyphs += 1;
                }
                x += font.advance(c) * k;
            }
        }
        fill(canvas, &segs, m, &Paint::Solid(color), n, masks);
    }
}

fn flatten(segs: &[Seg], m: &Mat) -> Vec<(P, P)> {
    let mut out = Vec::new();
    for s in segs {
        match *s {
            Seg::L(a, b) => out.push((apply(m, a), apply(m, b))),
            Seg::Q(a, c, b) => {
                let (a, c, b) = (apply(m, a), apply(m, c), apply(m, b));
                let len = (c.0 - a.0).hypot(c.1 - a.1) + (b.0 - c.0).hypot(b.1 - c.1);
                let nseg = ((len.sqrt() * 1.5) as usize).clamp(2, 24);
                let mut pts = vec![a];
                quad(a, c, b, nseg, &mut pts);
                out.extend(pts.windows(2).map(|w| (w[0], w[1])));
            }
        }
    }
    out
}

fn raster(canvas: &Canvas, segs: &[Seg], m: &Mat) -> Option<(i32, i32, usize, usize, Vec<f32>)> {
    cover(canvas, &flatten(segs, m))
}

fn cover(canvas: &Canvas, lines: &[(P, P)]) -> Option<(i32, i32, usize, usize, Vec<f32>)> {
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for (a, b) in lines {
        for p in [a, b] {
            x0 = x0.min(p.0);
            y0 = y0.min(p.1);
            x1 = x1.max(p.0);
            y1 = y1.max(p.1);
        }
    }
    if !(x0.is_finite() && x1.is_finite() && y0.is_finite() && y1.is_finite()) || lines.is_empty() {
        return None;
    }
    let ix0 = (x0.floor() as i32).max(0);
    let iy0 = (y0.floor() as i32).max(0);
    let ix1 = (x1.ceil() as i32).min(canvas.w as i32);
    let iy1 = (y1.ceil() as i32).min(canvas.h as i32);
    if ix1 <= ix0 || iy1 <= iy0 {
        return None;
    }
    let mut acc = Acc::new(ix0, iy0, (ix1 - ix0) as usize, (iy1 - iy0) as usize);
    for (a, b) in lines {
        acc.line(*a, *b);
    }
    Some((ix0, iy0, acc.w, acc.h, acc.coverage()))
}

fn paint_at(p: &Paint, x: f32, y: f32) -> [f32; 4] {
    match p {
        Paint::Solid(c) => *c,
        Paint::Bitmap { inv, img, repeat, smooth } => {
            let p = apply(inv, (x + 0.5, y + 0.5));
            img.sample(p.0, p.1, *repeat, *smooth)
        }
        Paint::Gradient { inv, radial, stops } => {
            let g = apply(inv, (x + 0.5, y + 0.5));
            let t = if *radial {
                g.0.hypot(g.1) / 16384.0
            } else {
                (g.0 + 16384.0) / 32768.0
            };
            let r = (t.clamp(0.0, 1.0) * 255.0).max(0.0);
            let mut prev = stops.first().map_or([0.0; 4], |s| rgba(&s.color));
            let mut prev_r = stops.first().map_or(0.0, |s| s.ratio as f32);
            if r <= prev_r {
                return prev;
            }
            for s in stops {
                let c = rgba(&s.color);
                let sr = s.ratio as f32;
                if r <= sr {
                    let u = if sr > prev_r {
                        (r - prev_r) / (sr - prev_r)
                    } else {
                        1.0
                    };
                    return [0, 1, 2, 3].map(|k| prev[k] + (c[k] - prev[k]) * u);
                }
                prev = c;
                prev_r = sr;
            }
            prev
        }
    }
}

fn composite(
    canvas: &mut Canvas,
    (x0, y0, w, h, cov): (i32, i32, usize, usize, Vec<f32>),
    paint: &Paint,
    n: &Node,
    masks: &[&Vec<f32>],
) {
    for y in 0..h {
        for x in 0..w {
            let mut c = cov[y * w + x];
            if c <= 0.003 {
                continue;
            }
            let (px, py) = (x0 as usize + x, y0 as usize + y);
            let i = py * canvas.w + px;
            for mk in masks {
                c *= mk[i];
            }
            let s = paint_at(paint, px as f32, py as f32);
            let rgb = [0, 1, 2].map(|k| (s[k] * n.mul[k] + n.add[k] / 255.0).clamp(0.0, 1.0));
            canvas.put(i, rgb, c * s[3] * n.mul[3], n.blend);
        }
    }
}

fn fill(canvas: &mut Canvas, segs: &[Seg], m: &Mat, paint: &Paint, n: &Node, masks: &[&Vec<f32>]) {
    if let Some(c) = raster(canvas, segs, m) {
        composite(canvas, c, paint, n, masks);
    }
}

/// Thin strokes: every flattened segment becomes a quad of width `2 * hw` pixels.
fn stroke(
    canvas: &mut Canvas,
    segs: &[Seg],
    m: &Mat,
    hw: f32,
    paint: &Paint,
    n: &Node,
    masks: &[&Vec<f32>],
) {
    let mut quads = Vec::new();
    for (a, b) in flatten(segs, m) {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l = dx.hypot(dy);
        if l < 1e-6 {
            continue;
        }
        let (nx, ny) = (-dy / l * hw, dx / l * hw);
        let (p0, p1, p2, p3) = (
            (a.0 + nx, a.1 + ny),
            (b.0 + nx, b.1 + ny),
            (b.0 - nx, b.1 - ny),
            (a.0 - nx, a.1 - ny),
        );
        quads.extend([(p0, p1), (p1, p2), (p2, p3), (p3, p0)]);
    }
    if let Some(c) = cover(canvas, &quads) {
        composite(canvas, c, paint, n, masks);
    }
}

/// `MovieClip` drawing API: `beginFill(rgb, alpha)`, `moveTo`, `lineTo`, `curveTo`, `endFill`; line styles are ignored.
fn draw_api(
    canvas: &mut Canvas,
    ops: &[(String, Vec<f64>)],
    m: &Mat,
    n: &Node,
    masks: &[&Vec<f32>],
) {
    let (mut segs, mut pos, mut start) = (Vec::<Seg>::new(), (0.0f32, 0.0f32), (0.0f32, 0.0f32));
    let mut paint: Option<Paint> = None;
    let flush =
        |canvas: &mut Canvas, segs: &mut Vec<Seg>, pos: P, start: P, paint: &Option<Paint>| {
            if pos != start {
                segs.push(Seg::L(pos, start));
            }
            if let Some(p) = paint {
                fill(canvas, segs, m, p, n, masks);
            }
            segs.clear();
        };
    for (name, a) in ops {
        let g = |i: usize| a.get(i).copied().unwrap_or(0.0) as f32;
        match name.as_str() {
            "clear" => {
                segs.clear();
                paint = None;
            }
            "beginFill" => {
                flush(canvas, &mut segs, pos, start, &paint);
                let rgb = g(0) as u32;
                let al = a.get(1).map_or(1.0, |v| *v as f32 / 100.0);
                paint = Some(Paint::Solid([
                    (rgb >> 16 & 255) as f32 / 255.0,
                    (rgb >> 8 & 255) as f32 / 255.0,
                    (rgb & 255) as f32 / 255.0,
                    al,
                ]));
            }
            "endFill" => {
                flush(canvas, &mut segs, pos, start, &paint);
                paint = None;
            }
            "moveTo" => {
                pos = (g(0), g(1));
                start = pos;
            }
            "lineTo" => {
                let e = (g(0), g(1));
                segs.push(Seg::L(pos, e));
                pos = e;
            }
            "curveTo" => {
                let e = (g(2), g(3));
                segs.push(Seg::Q(pos, (g(0), g(1)), e));
                pos = e;
            }
            _ => {}
        }
    }
    flush(canvas, &mut segs, pos, start, &paint);
}

pub const VIEW_IDENT: Mat = IDENT;
