//! Flat, painter-ordered snapshot of the display list for a renderer: world matrices, accumulated colour transforms,
//! blend modes and mask ranges. Pure data; nothing is drawn here.
use ss_gfx_formats::{Filter, Matrix};

use crate::clip::Kind;
use crate::host::Host;
use crate::value::{ClipId, Value};
use crate::vm::Vm;

#[derive(Debug, Clone, PartialEq)]
pub enum NodeKind {
    Shape(u16),
    Text { char_id: u16, text: String },
    /// Drawing API calls (`beginFill`, `lineStyle`, `moveTo`, `lineTo`, `curveTo`, `clear`, `endFill`) of a sprite.
    Draw(Vec<(String, Vec<f64>)>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub kind: NodeKind,
    /// World matrix `[a, b, c, d, tx, ty]` in pixels: `x' = a x + c y + tx`, `y' = b x + d y + ty`.
    pub m: [f32; 6],
    /// Accumulated colour transform: multipliers (R, G, B, alpha) in 0..1 and offsets (R, G, B) in 0..255.
    pub mul: [f32; 4],
    pub add: [f32; 3],
    /// SWF blend mode (0 and 1 normal, 2 layer, 3 multiply ... 14 hardlight), inherited from the nearest ancestor.
    pub blend: u8,
    /// Mask groups this node is clipped by.
    pub masks: Vec<u32>,
    /// Set on the nodes that define a mask group: they are not drawn, they fill the group's coverage.
    pub mask_def: Option<u32>,
    /// Filters of the node's placement and of its ancestors, outermost first.
    pub filters: Vec<Filter>,
}

type Mat = [f64; 6];

fn mul_mat(p: &Mat, l: &Mat) -> Mat {
    [
        p[0] * l[0] + p[2] * l[1],
        p[1] * l[0] + p[3] * l[1],
        p[0] * l[2] + p[2] * l[3],
        p[1] * l[2] + p[3] * l[3],
        p[0] * l[4] + p[2] * l[5] + p[4],
        p[1] * l[4] + p[3] * l[5] + p[5],
    ]
}

struct Ctx<'a> {
    m: Mat,
    mul: [f64; 3],
    add: [f64; 3],
    alpha: f64,
    blend: u8,
    masks: &'a [u32],
    filters: &'a [Filter],
}

impl<H: Host> Vm<H> {
    fn local_matrix(&self, c: ClipId) -> Mat {
        let cl = self.clip(c);
        let (xs, ys, rot) = (cl.xscale / 100.0, cl.yscale / 100.0, cl.rotation.to_radians());
        if let Some(Matrix { scale, rotate_skew, .. }) = &cl.pl.matrix
            && cl.pl.dec == (cl.xscale, cl.yscale, cl.rotation)
        {
            let (a, d) = scale.map_or((1.0, 1.0), |(a, d)| (a as f64, d as f64));
            let (b, c) = rotate_skew.map_or((0.0, 0.0), |(b, c)| (b as f64, c as f64));
            return [a, b, c, d, cl.x, cl.y];
        }
        [xs * rot.cos(), xs * rot.sin(), -ys * rot.sin(), ys * rot.cos(), cl.x, cl.y]
    }

    /// Display list in painter order, parents before children, children by depth.
    pub fn render_nodes(&self) -> Vec<Node> {
        let mut out = Vec::new();
        let mut groups = 0;
        if let Some(r) = self.root {
            let ctx = Ctx { m: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], mul: [1.0; 3], add: [0.0; 3], alpha: 1.0, blend: 0, masks: &[], filters: &[] };
            self.walk_nodes(r, &ctx, &mut groups, &mut out, None);
        }
        out
    }

    fn walk_nodes(&self, c: ClipId, p: &Ctx, groups: &mut u32, out: &mut Vec<Node>, mask_def: Option<u32>) {
        let cl = self.clip(c);
        if cl.removed || !cl.visible {
            return;
        }
        let m = mul_mat(&p.m, &self.local_matrix(c));
        let (mut mul, mut add) = ([1.0; 3], [0.0; 3]);
        if let Some(t) = cl.color_transform {
            mul = [t[0], t[1], t[2]];
            add = [t[4], t[5], t[6]];
        } else if let Some(cx) = &cl.pl.cx {
            if let Some(k) = cx.mul {
                mul = [k[0] as f64 / 256.0, k[1] as f64 / 256.0, k[2] as f64 / 256.0];
            }
            if let Some(a) = cx.add {
                add = [a[0] as f64, a[1] as f64, a[2] as f64];
            }
        }
        let alpha = p.alpha * (cl.alpha / 100.0).max(0.0);
        let own_filters: Vec<Filter> = p.filters.iter().chain(cl.pl.filters.iter()).cloned().collect();
        let ctx = Ctx {
            m,
            mul: [p.mul[0] * mul[0], p.mul[1] * mul[1], p.mul[2] * mul[2]],
            add: [p.add[0] * mul[0] + add[0], p.add[1] * mul[1] + add[1], p.add[2] * mul[2] + add[2]],
            alpha,
            blend: if cl.pl.blend > 1 { cl.pl.blend } else { p.blend },
            masks: p.masks,
            filters: &own_filters,
        };
        let push = |kind: NodeKind, out: &mut Vec<Node>| {
            out.push(Node {
                kind,
                m: m.map(|v| v as f32),
                mul: [ctx.mul[0] as f32, ctx.mul[1] as f32, ctx.mul[2] as f32, ctx.alpha as f32],
                add: ctx.add.map(|v| v as f32),
                blend: ctx.blend,
                masks: ctx.masks.to_vec(),
                mask_def,
                filters: ctx.filters.to_vec(),
            })
        };
        match cl.kind {
            Kind::Static => push(NodeKind::Shape(cl.char_id), out),
            Kind::Text => {
                let text = match self.get_member(&Value::Clip(c), "text") {
                    Value::Undefined | Value::Null => String::new(),
                    v => self.to_str(&v).to_string(),
                };
                push(NodeKind::Text { char_id: cl.char_id, text }, out)
            }
            Kind::Sprite => {
                if !cl.draw.is_empty() {
                    push(NodeKind::Draw(cl.draw.clone()), out);
                }
            }
        }
        let mut active: Vec<(i32, u32)> = Vec::new();
        for (&depth, &k) in &cl.children {
            active.retain(|(until, _)| depth <= *until);
            let mut masks = p.masks.to_vec();
            masks.extend(active.iter().map(|(_, g)| *g));
            let child_ctx = Ctx { m: ctx.m, mul: ctx.mul, add: ctx.add, alpha: ctx.alpha, blend: ctx.blend, masks: &masks, filters: ctx.filters };
            match self.clip(k).pl.clip_depth {
                Some(until) => {
                    *groups += 1;
                    let g = *groups;
                    self.walk_nodes(k, &child_ctx, groups, out, Some(g));
                    active.push((i32::from(until), g));
                }
                None => self.walk_nodes(k, &child_ctx, groups, out, mask_def),
            }
        }
    }
}
