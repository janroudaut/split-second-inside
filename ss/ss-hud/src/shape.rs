//! Shape records regrouped by style: one edge list per fill and line style, ready to rasterise.
use ss_gfx_formats::shape::{FillStyle, LineStyle, Shape, ShapeRecord, Styles};

use crate::raster::P;

#[derive(Clone, Copy, Debug)]
pub enum Seg {
    L(P, P),
    Q(P, P, P),
}

impl Seg {
    fn rev(self) -> Seg {
        match self {
            Seg::L(a, b) => Seg::L(b, a),
            Seg::Q(a, c, b) => Seg::Q(b, c, a),
        }
    }
}

#[derive(Default)]
pub struct Group {
    pub fills: Vec<FillStyle>,
    pub lines: Vec<LineStyle>,
    pub fill_segs: Vec<Vec<Seg>>,
    pub line_segs: Vec<Vec<Seg>>,
}

impl Group {
    fn new(s: &Styles) -> Group {
        Group {
            fills: s.fills.clone(),
            lines: s.lines.clone(),
            fill_segs: vec![Vec::new(); s.fills.len()],
            line_segs: vec![Vec::new(); s.lines.len()],
        }
    }
}

pub fn prepare(shape: &Shape) -> Vec<Group> {
    let mut groups = vec![Group::new(&shape.styles)];
    let (mut pos, mut f0, mut f1, mut ln) = ((0.0f32, 0.0f32), 0usize, 0usize, 0usize);
    for r in &shape.records {
        let seg = match r {
            ShapeRecord::StyleChange {
                move_to,
                fill0,
                fill1,
                line,
                new_styles,
            } => {
                if let Some(s) = new_styles {
                    groups.push(Group::new(s));
                    (f0, f1, ln) = (0, 0, 0);
                }
                if let Some(m) = move_to {
                    pos = (m.0 as f32, m.1 as f32);
                }
                f0 = fill0.map_or(f0, |v| v as usize);
                f1 = fill1.map_or(f1, |v| v as usize);
                ln = line.map_or(ln, |v| v as usize);
                continue;
            }
            ShapeRecord::Line { dx, dy } => {
                let e = (pos.0 + *dx as f32, pos.1 + *dy as f32);
                let s = Seg::L(pos, e);
                pos = e;
                s
            }
            ShapeRecord::Curve { cx, cy, ax, ay } => {
                let c = (pos.0 + *cx as f32, pos.1 + *cy as f32);
                let e = (c.0 + *ax as f32, c.1 + *ay as f32);
                let s = Seg::Q(pos, c, e);
                pos = e;
                s
            }
        };
        let g = groups.last_mut().expect("one group");
        if f1 > 0 && f1 <= g.fill_segs.len() {
            g.fill_segs[f1 - 1].push(seg);
        }
        if f0 > 0 && f0 <= g.fill_segs.len() {
            g.fill_segs[f0 - 1].push(seg.rev());
        }
        if ln > 0 && ln <= g.line_segs.len() {
            g.line_segs[ln - 1].push(seg);
        }
    }
    groups
}

/// Outline of a font glyph: every edge forward, whatever its fill flags; open contours are closed.
pub fn glyph(recs: &[ShapeRecord]) -> Vec<Seg> {
    let mut out = Vec::new();
    let (mut pos, mut start) = ((0.0f32, 0.0f32), (0.0f32, 0.0f32));
    for r in recs {
        match r {
            ShapeRecord::StyleChange {
                move_to: Some(m), ..
            } => {
                if pos != start {
                    out.push(Seg::L(pos, start));
                }
                pos = (m.0 as f32, m.1 as f32);
                start = pos;
            }
            ShapeRecord::StyleChange { .. } => {}
            ShapeRecord::Line { dx, dy } => {
                let e = (pos.0 + *dx as f32, pos.1 + *dy as f32);
                out.push(Seg::L(pos, e));
                pos = e;
            }
            ShapeRecord::Curve { cx, cy, ax, ay } => {
                let c = (pos.0 + *cx as f32, pos.1 + *cy as f32);
                let e = (c.0 + *ax as f32, c.1 + *ay as f32);
                out.push(Seg::Q(pos, c, e));
                pos = e;
            }
        }
    }
    if pos != start {
        out.push(Seg::L(pos, start));
    }
    out
}
