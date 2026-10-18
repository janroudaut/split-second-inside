//! Immutable movie definition built from a parsed `GfxFile`: timelines, characters, code blocks.
use std::collections::HashMap;
use std::rc::Rc;

use ss_gfx_formats::{Action, ColorTransform, EditText, GfxFile, Matrix, Place, Tag};

/// A decoded action block. Function bodies are index ranges of the same block.
#[derive(Debug)]
pub struct Code {
    pub actions: Vec<Action>,
    pub by_offset: HashMap<u32, usize>,
}

impl Code {
    pub fn new(actions: Vec<Action>) -> Rc<Code> {
        let by_offset = actions.iter().enumerate().map(|(i, a)| (a.offset, i)).collect();
        Rc::new(Code { actions, by_offset })
    }

    /// Offset of the byte after action `i`.
    pub fn next_offset(&self, i: usize) -> u32 {
        self.actions.get(i + 1).map_or(self.actions[i].offset + 1, |a| a.offset)
    }
}

#[derive(Debug, Clone)]
pub enum Op {
    Place(Rc<Place>),
    Remove(u16),
    Action(Rc<Code>),
}

#[derive(Debug, Default)]
pub struct Timeline {
    /// Frame `n` (1-based) is `frames[n - 1]`.
    pub frames: Vec<Vec<Op>>,
    pub labels: Vec<(String, u32)>,
}

impl Timeline {
    fn build(tags: &[Tag]) -> Timeline {
        let mut t = Timeline::default();
        let mut cur = Vec::new();
        let mut pending = false;
        for tag in tags {
            match tag {
                Tag::ShowFrame => {
                    t.frames.push(std::mem::take(&mut cur));
                    pending = false;
                }
                Tag::PlaceObject(p) => {
                    cur.push(Op::Place(Rc::new(p.clone())));
                    pending = true;
                }
                Tag::RemoveObject2 { depth } => {
                    cur.push(Op::Remove(*depth));
                    pending = true;
                }
                Tag::DoAction(a) => {
                    cur.push(Op::Action(Code::new(a.clone())));
                    pending = true;
                }
                Tag::FrameLabel { label, .. } => t.labels.push((label.clone(), t.frames.len() as u32 + 1)),
                _ => {}
            }
        }
        if pending || t.frames.is_empty() {
            t.frames.push(cur);
        }
        t
    }

    pub fn len(&self) -> u32 {
        self.frames.len() as u32
    }

    pub fn label(&self, name: &str) -> Option<u32> {
        self.labels.iter().find(|(l, _)| l.eq_ignore_ascii_case(name)).map(|(_, f)| *f)
    }
}

pub enum Char {
    Sprite(Rc<Timeline>),
    Text(Rc<EditText>),
    /// Shapes, buttons and morphs: placed, never scripted.
    Static,
}

pub struct MovieDef {
    pub root: Rc<Timeline>,
    pub chars: HashMap<u16, Char>,
    /// Linkage name to character id.
    pub exports: HashMap<String, u16>,
    pub init: Vec<Rc<Code>>,
    /// Bitmap symbols by name: (width, height) of the external image.
    pub images: HashMap<String, (u16, u16)>,
    pub frame_rate: f32,
    /// Bounds in pixels `[xmin, ymin, xmax, ymax]` of shapes and edit texts, for `_width` / `_height`.
    pub bounds: HashMap<u16, [f64; 4]>,
}

impl MovieDef {
    pub fn new(f: &GfxFile) -> MovieDef {
        let mut chars = HashMap::new();
        let mut init = Vec::new();
        let mut bounds = HashMap::new();
        let px = |r: &ss_gfx_formats::Rect| [r.xmin as f64 / 20.0, r.ymin as f64 / 20.0, r.xmax as f64 / 20.0, r.ymax as f64 / 20.0];
        f.walk(&mut |t| match t {
            Tag::DefineSprite(s) => {
                chars.insert(s.id, Char::Sprite(Rc::new(Timeline::build(&s.tags))));
            }
            Tag::DefineEditText(e) => {
                bounds.insert(e.id, px(&e.bounds));
                chars.insert(e.id, Char::Text(Rc::new(e.clone())));
            }
            Tag::DefineShape(s) => {
                bounds.insert(s.id, px(&s.bounds));
                chars.insert(s.id, Char::Static);
            }
            Tag::DefineButton2(b) => {
                chars.insert(b.id, Char::Static);
            }
            Tag::DefineMorphShape { id, .. } => {
                chars.insert(*id, Char::Static);
            }
            Tag::DoInitAction { actions, .. } => init.push(Code::new(actions.clone())),
            _ => {}
        });
        MovieDef {
            root: Rc::new(Timeline::build(&f.tags)),
            chars,
            exports: f.exports().map(|(id, n)| (n.clone(), *id)).collect(),
            images: {
                let by_id: HashMap<u16, (u16, u16)> = f.external_images().map(|i| (i.id, (i.width, i.height))).collect();
                let named = f.external_images().map(|i| (i.name.clone(), (i.width, i.height)));
                let exported = f.exports().filter_map(|(id, n)| by_id.get(id).map(|d| (n.clone(), *d)));
                named.chain(exported).collect()
            },
            init,
            frame_rate: f.frame_rate,
            bounds,
        }
    }
}

/// Matrix to (x, y, xscale %, yscale %, rotation degrees).
pub fn decompose(m: &Matrix) -> (f64, f64, f64, f64, f64) {
    let (a, d) = m.scale.map_or((1.0, 1.0), |(a, d)| (a as f64, d as f64));
    let (b, c) = m.rotate_skew.map_or((0.0, 0.0), |(b, c)| (b as f64, c as f64));
    let xs = a.hypot(b) * 100.0;
    let ys = d.hypot(c) * 100.0;
    let rot = b.atan2(a).to_degrees();
    (m.translate.0 as f64 / 20.0, m.translate.1 as f64 / 20.0, xs, ys, rot)
}

/// A colour transform without multiply terms multiplies by 256 (SWF `HasMultTerms` = 0), so the alpha returns to 100.
pub fn alpha_percent(c: &ColorTransform) -> Option<f64> {
    Some(c.mul.map_or(100.0, |m| m[3] as f64 / 256.0 * 100.0))
}
