//! Movie clip instances: display list, timeline stepping, frame scripts, host-driven events.
use std::collections::BTreeMap;
use std::rc::Rc;

use ss_gfx_formats::{ColorTransform, Filter, GfxFile, Matrix, Place};

use crate::def::{Char, Code, MovieDef, Op, Timeline, alpha_percent, decompose};
use crate::host::{Arg, Host};
use crate::interp::Frame;
use crate::value::{ClipId, ObjId, Value};
use crate::vm::{Class, R, Scope, ScopeEntry, SuperCtx, Vm, VmError, fail};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Sprite,
    Text,
    Static,
}

pub struct Clip {
    pub kind: Kind,
    pub tl: Option<Rc<Timeline>>,
    pub char_id: u16,
    pub parent: Option<ClipId>,
    pub name: Rc<str>,
    pub depth: i32,
    pub children: BTreeMap<i32, ClipId>,
    pub cur: u32,
    pub playing: bool,
    pub obj: ObjId,
    pub x: f64,
    pub y: f64,
    pub xscale: f64,
    pub yscale: f64,
    pub rotation: f64,
    pub alpha: f64,
    pub visible: bool,
    /// `Transform.colorTransform` assigned by script: multipliers then offsets (R, G, B, A).
    pub color_transform: Option<[f64; 8]>,
    pub from_timeline: bool,
    pub removed: bool,
    /// Drawing API calls in order: (method, arguments).
    pub draw: Vec<(String, Vec<f64>)>,
    pub pl: PlaceState,
}

/// What the display list placed on the clip and the clip properties cannot hold: the full matrix (skew), the colour
/// transform, the blend mode and the mask range of the `PlaceObject2/3`.
#[derive(Clone, Default)]
pub struct PlaceState {
    pub matrix: Option<Matrix>,
    pub cx: Option<ColorTransform>,
    pub blend: u8,
    pub clip_depth: Option<u16>,
    pub filters: Vec<Filter>,
    /// (xscale, yscale, rotation) decomposed from `matrix`; a script write that changes them recomposes the matrix.
    pub dec: (f64, f64, f64),
}

/// Placement attributes that may or may not be present in a `PlaceObject2`.
#[derive(Clone, Default)]
pub struct Xf {
    pub matrix: Option<Matrix>,
    pub cx: Option<ColorTransform>,
    pub blend: Option<u8>,
    pub clip_depth: Option<u16>,
    pub filters: Vec<Filter>,
}

#[derive(Clone)]
struct State {
    ch: u16,
    name: Option<String>,
    xf: Xf,
}

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in s.chars() {
        match c {
            '<' => inside = true,
            '>' if inside => inside = false,
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    out
}

impl<H: Host> Vm<H> {
    pub(crate) fn clip(&self, c: ClipId) -> &Clip {
        &self.clips[c.0 as usize]
    }

    pub(crate) fn clip_mut(&mut self, c: ClipId) -> &mut Clip {
        &mut self.clips[c.0 as usize]
    }

    pub fn root(&self) -> Option<ClipId> {
        self.root
    }

    pub fn clip_path(&self, c: ClipId) -> String {
        let cl = self.clip(c);
        match cl.parent {
            None => "_level0".into(),
            Some(p) => format!("{}.{}", self.clip_path(p), if cl.name.is_empty() { format!("instance{}", c.0) } else { cl.name.to_string() }),
        }
    }

    pub(crate) fn clip_label(&self, c: ClipId, name: &str) -> Option<u32> {
        self.clip(c).tl.as_ref()?.label(name)
    }

    pub(crate) fn clip_member(&self, c: ClipId, name: &str) -> Option<(Value, Option<ObjId>)> {
        let cl = self.clip(c);
        let num = |n: f64| Some((Value::Num(n), None));
        match name {
            "_x" => return num(cl.x),
            "_y" => return num(cl.y),
            "_xscale" => return num(cl.xscale),
            "_yscale" => return num(cl.yscale),
            "_rotation" => return num(cl.rotation),
            "_alpha" => return num(cl.alpha),
            "_visible" => return Some((Value::Bool(cl.visible), None)),
            "_currentframe" => return num(cl.cur as f64),
            "_totalframes" | "_framesloaded" => return num(cl.tl.as_ref().map_or(1, |t| t.len()) as f64),
            "_name" => return Some((Value::Str(cl.name.clone()), None)),
            "_target" => return Some((Value::str(&self.clip_path(c).replace('.', "/")), None)),
            "_xmouse" => return num(self.mouse.0),
            "_ymouse" => return num(self.mouse.1),
            "_root" | "_level0" => return self.root.map(|r| (Value::Clip(r), None)),
            "_parent" => return cl.parent.map(|p| (Value::Clip(p), None)),
            "_width" | "_height" => {
                let b = self.clip_bounds(c, 0);
                let (w, h) = b.map_or((0.0, 0.0), |b| (b[2] - b[0], b[3] - b[1]));
                return num(if name == "_width" { w * cl.xscale.abs() / 100.0 } else { h * cl.yscale.abs() / 100.0 });
            }
            "textWidth" | "textHeight" if cl.kind == Kind::Text => {
                let m = self.text_size(c)?;
                return num(if name == "textWidth" { m.0 } else { m.1 });
            }
            _ => {}
        }
        if let Some(&k) = cl.children.values().find(|&&k| &*self.clip(k).name == name && !self.clip(k).removed) {
            return Some((Value::Clip(k), None));
        }
        self.lookup(cl.obj, name)
    }

    /// Bounds of a clip in its own coordinates: its character's, or the union of its visible children's (translated and scaled).
    fn clip_bounds(&self, c: ClipId, depth: u8) -> Option<[f64; 4]> {
        let cl = self.clip(c);
        if cl.removed || depth > 16 {
            return None;
        }
        if let Some(b) = self.def.as_ref().and_then(|d| d.bounds.get(&cl.char_id)) {
            if cl.kind != Kind::Sprite {
                return Some(*b);
            }
        }
        let mut out: Option<[f64; 4]> = None;
        for &k in cl.children.values() {
            let ch = self.clip(k);
            if !ch.visible {
                continue;
            }
            let Some(b) = self.clip_bounds(k, depth + 1) else { continue };
            let (sx, sy) = (ch.xscale / 100.0, ch.yscale / 100.0);
            let (x0, x1) = (b[0] * sx + ch.x, b[2] * sx + ch.x);
            let (y0, y1) = (b[1] * sy + ch.y, b[3] * sy + ch.y);
            let r = [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)];
            out = Some(out.map_or(r, |o| [o[0].min(r[0]), o[1].min(r[1]), o[2].max(r[2]), o[3].max(r[3])]));
        }
        out
    }

    fn text_size(&self, c: ClipId) -> Option<(f64, f64)> {
        let cl = self.clip(c);
        let Some(Char::Text(t)) = self.def.as_ref().and_then(|d| d.chars.get(&cl.char_id)) else { return None };
        let text = self.lookup(cl.obj, "text").map(|(v, _)| self.to_str(&v)).unwrap_or_else(|| "".into());
        self.host.text_metrics(t.font_id?, t.font_height.unwrap_or(240) as f64 / 20.0, &text)
    }

    pub(crate) fn clip_set(&mut self, c: ClipId, name: &str, v: Value) {
        let n = self.to_num(&v);
        // Flash ignores a NaN assigned to a numeric clip property.
        if n.is_nan() && matches!(name, "_x" | "_y" | "_xscale" | "_yscale" | "_rotation" | "_alpha") {
            return;
        }
        let cl = self.clip_mut(c);
        match name {
            "_x" => cl.x = n,
            "_y" => cl.y = n,
            "_xscale" => cl.xscale = n,
            "_yscale" => cl.yscale = n,
            "_rotation" => cl.rotation = n,
            "_alpha" => cl.alpha = n,
            "_visible" => {
                let b = match v {
                    Value::Bool(b) => b,
                    _ => n != 0.0 && !n.is_nan(),
                };
                self.clip_mut(c).visible = b;
            }
            "_name" => {
                let s = self.to_str(&v);
                self.clip_mut(c).name = s;
            }
            _ => {
                let o = cl.obj;
                self.obj_mut(o).props.insert(name.into(), v);
            }
        }
    }

    pub(crate) fn clip_set_playing(&mut self, c: ClipId, p: bool) {
        self.clip_mut(c).playing = p;
    }

    fn apply_xf(&mut self, c: ClipId, xf: &Xf) {
        let cl = self.clip_mut(c);
        if let Some(m) = &xf.matrix {
            (cl.x, cl.y, cl.xscale, cl.yscale, cl.rotation) = decompose(m);
            cl.pl.matrix = Some(*m);
            cl.pl.dec = (cl.xscale, cl.yscale, cl.rotation);
        }
        if xf.cx.is_some() {
            cl.pl.cx = xf.cx;
        }
        if let Some(b) = xf.blend {
            cl.pl.blend = b;
        }
        if xf.clip_depth.is_some() {
            cl.pl.clip_depth = xf.clip_depth;
        }
        if !xf.filters.is_empty() {
            cl.pl.filters = xf.filters.clone();
        }
        if let Some(a) = xf.cx.as_ref().and_then(alpha_percent) {
            cl.alpha = a;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn create_clip(&mut self, parent: Option<ClipId>, depth: i32, ch: Option<u16>, name: &str, from_timeline: bool, xf: &Xf, init: Option<ObjId>) -> ClipId {
        let def = self.def.clone();
        let (kind, tl, text) = match (ch, &def) {
            (None, Some(d)) if parent.is_none() => (Kind::Sprite, Some(d.root.clone()), None),
            (Some(id), Some(d)) => match d.chars.get(&id) {
                Some(Char::Sprite(t)) => (Kind::Sprite, Some(t.clone()), None),
                Some(Char::Text(t)) => (Kind::Text, None, Some(t.clone())),
                _ => (Kind::Static, None, None),
            },
            _ => (Kind::Sprite, None, None),
        };
        let ctor = ch.and_then(|i| self.classes.get(&i).cloned());
        let proto = match ctor.as_ref().map(|k| self.get_member(k, "prototype")) {
            Some(Value::Object(p)) => p,
            _ => self.protos.movieclip,
        };
        let obj = self.alloc(Class::Plain, Some(proto));
        if let Some(t) = &text {
            let (plain, html) = match &t.text {
                Some(s) if t.is_html() => (strip_tags(s), s.clone()),
                Some(s) => (s.clone(), s.clone()),
                None => (String::new(), String::new()),
            };
            let o = self.obj_mut(obj);
            o.props.insert("text".into(), Value::str(&plain));
            o.props.insert("htmlText".into(), Value::str(&html));
            o.props.insert("variable".into(), Value::str(&t.variable));
        }
        if let Some(i) = init {
            let props: Vec<_> = self.obj(i).props.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            self.obj_mut(obj).props.extend(props);
        }
        let id = ClipId(self.clips.len() as u32);
        self.clips.push(Clip {
            kind,
            tl,
            char_id: ch.unwrap_or(0),
            parent,
            name: name.into(),
            depth,
            children: BTreeMap::new(),
            cur: 1,
            playing: true,
            obj,
            x: 0.0,
            y: 0.0,
            xscale: 100.0,
            yscale: 100.0,
            rotation: 0.0,
            alpha: 100.0,
            visible: true,
            color_transform: None,
            from_timeline,
            removed: false,
            draw: Vec::new(),
            pl: PlaceState::default(),
        });
        self.apply_xf(id, xf);
        if let Some(p) = parent {
            if let Some(old) = self.clip(p).children.get(&depth).copied() {
                self.remove_clip(old);
            }
            self.clip_mut(p).children.insert(depth, id);
        }
        if self.clip(id).tl.is_some() {
            self.run_frame_ops(id, 1, true);
        }
        if let Some(k) = ctor {
            let sup = self.ctor_super(Some(proto));
            if let Err(e) = self.call_value(&k, Value::Clip(id), vec![], sup) {
                self.diag(format!("constructor of {}: {e}", self.clip_path(id)));
            }
        }
        id
    }

    pub fn remove_clip(&mut self, c: ClipId) {
        if self.clip(c).removed {
            return;
        }
        self.clip_mut(c).removed = true;
        let kids: Vec<ClipId> = self.clip(c).children.values().copied().collect();
        for k in kids {
            self.remove_clip(k);
        }
        if let Some(p) = self.clip(c).parent {
            let d = self.clip(c).depth;
            if self.clip(p).children.get(&d) == Some(&c) {
                self.clip_mut(p).children.remove(&d);
            }
        }
    }

    fn place_xf(p: &Place) -> Xf {
        Xf { matrix: p.matrix, cx: p.color_transform, blend: p.blend_mode, clip_depth: p.clip_depth, filters: p.filters.clone() }
    }

    fn run_frame_ops(&mut self, c: ClipId, frame: u32, actions: bool) {
        let Some(tl) = self.clip(c).tl.clone() else { return };
        let Some(ops) = tl.frames.get(frame as usize - 1) else { return };
        for op in ops {
            match op {
                Op::Place(p) => {
                    let depth = p.depth as i32;
                    let existing = self.clip(c).children.get(&depth).copied();
                    match (p.is_move, p.character) {
                        (false, Some(ch)) => {
                            self.create_clip(Some(c), depth, Some(ch), p.name.as_deref().unwrap_or(""), true, &Self::place_xf(p), None);
                        }
                        (true, None) => {
                            if let Some(e) = existing {
                                self.apply_xf(e, &Self::place_xf(p));
                            }
                        }
                        (true, Some(ch)) => {
                            let mut xf = Self::place_xf(p);
                            let name = match existing {
                                Some(e) => {
                                    let o = self.clip(e);
                                    if xf.matrix.is_none() {
                                        xf.matrix = Some(Matrix { scale: None, rotate_skew: None, translate: ((o.x * 20.0) as i32, (o.y * 20.0) as i32) });
                                    }
                                    let n = o.name.to_string();
                                    self.remove_clip(e);
                                    n
                                }
                                None => String::new(),
                            };
                            self.create_clip(Some(c), depth, Some(ch), p.name.as_deref().unwrap_or(&name), true, &xf, None);
                        }
                        (false, None) => {}
                    }
                }
                Op::Remove(d) => {
                    if let Some(k) = self.clip(c).children.get(&(*d as i32)).copied()
                        && self.clip(k).from_timeline
                    {
                        self.remove_clip(k);
                    }
                }
                Op::Action(code) => {
                    if actions {
                        self.queue.push_back((c, code.clone()));
                    }
                }
            }
        }
    }

    fn rebuild(&mut self, c: ClipId, tl: &Timeline, n: u32) {
        let mut st: BTreeMap<u16, State> = BTreeMap::new();
        for fr in 1..=n {
            for op in &tl.frames[fr as usize - 1] {
                match op {
                    Op::Place(p) => match (p.is_move, p.character) {
                        (_, Some(ch)) => {
                            let old = st.get(&p.depth).filter(|_| p.is_move).cloned();
                            let mut s = State { ch, name: p.name.clone(), xf: Self::place_xf(p) };
                            if let Some(o) = old {
                                s.xf.matrix = s.xf.matrix.or(o.xf.matrix);
                                s.xf.cx = s.xf.cx.or(o.xf.cx);
                                s.xf.blend = s.xf.blend.or(o.xf.blend);
                                s.xf.clip_depth = s.xf.clip_depth.or(o.xf.clip_depth);
                                if s.xf.filters.is_empty() {
                                    s.xf.filters = o.xf.filters;
                                }
                                s.name = s.name.or(o.name);
                            }
                            st.insert(p.depth, s);
                        }
                        (true, None) => {
                            if let Some(s) = st.get_mut(&p.depth) {
                                s.xf.matrix = p.matrix.or(s.xf.matrix);
                                s.xf.cx = p.color_transform.or(s.xf.cx);
                            }
                        }
                        _ => {}
                    },
                    Op::Remove(d) => {
                        st.remove(d);
                    }
                    Op::Action(_) => {}
                }
            }
        }
        let kids: Vec<(i32, ClipId)> = self.clip(c).children.iter().map(|(d, k)| (*d, *k)).filter(|(_, k)| self.clip(*k).from_timeline).collect();
        for (d, k) in kids {
            let keep = u16::try_from(d).ok().and_then(|d| st.get(&d)).is_some_and(|s| s.ch == self.clip(k).char_id);
            if !keep {
                self.remove_clip(k);
            }
        }
        for (d, s) in st {
            if !self.clip(c).children.contains_key(&(d as i32)) {
                self.create_clip(Some(c), d as i32, Some(s.ch), s.name.as_deref().unwrap_or(""), true, &s.xf, None);
            }
        }
    }

    /// Moves a clip to frame `frame` (1-based, clamped). Frame scripts of the target frame are queued.
    pub(crate) fn clip_goto(&mut self, c: ClipId, frame: u32, play: Option<bool>) {
        let Some(tl) = self.clip(c).tl.clone() else { return };
        let n = frame.clamp(1, tl.len());
        let cur = self.clip(c).cur;
        if let Some(p) = play {
            self.clip_mut(c).playing = p;
        }
        self.clip_mut(c).cur = n;
        if n > cur {
            for fr in cur + 1..=n {
                self.run_frame_ops(c, fr, fr == n);
            }
        } else {
            self.rebuild(c, &tl, n);
            for op in &tl.frames[n as usize - 1] {
                if let Op::Action(code) = op {
                    self.queue.push_back((c, code.clone()));
                }
            }
        }
    }

    /// `gotoAndPlay` / `gotoAndStop` argument: a frame number or a label.
    pub(crate) fn goto_value(&mut self, c: ClipId, v: &Value, bias: u32, play: Option<bool>) {
        let frame = match v {
            Value::Num(n) => Some(*n as u32 + bias),
            Value::Str(s) => self.clip_label(c, s).or_else(|| s.trim().parse::<u32>().ok().map(|n| n + bias)),
            _ => None,
        };
        match frame {
            Some(f) => self.clip_goto(c, f, play),
            None => {
                let d = format!("goto {}: no such frame or label in {}", self.to_str(v), self.clip_path(c));
                self.diag(d)
            }
        }
    }

    /// Clips that advance this tick, parents first. With `_global.gfxExtensions` on, a clip whose `noAdvance` is true,
    /// or that is invisible while `_global.noInvisibleAdvance` is true, freezes its whole subtree **[inf]**.
    fn tree_order(&self) -> Vec<ClipId> {
        fn go<H: Host>(vm: &Vm<H>, c: ClipId, ext: bool, no_invisible: bool, out: &mut Vec<ClipId>) {
            let cl = vm.clip(c);
            if ext && ((no_invisible && !cl.visible) || vm.lookup(cl.obj, "noAdvance").is_some_and(|(v, _)| vm.to_bool(&v))) {
                return;
            }
            out.push(c);
            for &k in cl.children.values() {
                go(vm, k, ext, no_invisible, out);
            }
        }
        let flag = |n: &str| self.lookup(self.global, n).is_some_and(|(v, _)| self.to_bool(&v));
        let mut out = Vec::new();
        if let Some(r) = self.root {
            go(self, r, flag("gfxExtensions"), flag("noInvisibleAdvance"), &mut out);
        }
        out
    }

    pub(crate) fn run_code(&mut self, c: ClipId, code: &Rc<Code>) {
        let scope = Some(Rc::new(Scope { entry: ScopeEntry::Clip(c), parent: None }));
        let mut fr = Frame::new(code.clone(), Rc::new(Vec::new()), scope, Value::Clip(c), c, None, false, Vec::new());
        let n = code.actions.len();
        let prev = self.running.replace(c);
        if let Err(e) = self.exec(&mut fr, 0, n) {
            self.diag(format!("script error: {e}"));
        }
        self.running = prev;
    }

    fn run_queue(&mut self) {
        while let Some((c, code)) = self.queue.pop_front() {
            if !self.clip(c).removed {
                self.run_code(c, &code);
            }
        }
    }

    /// Loads a movie as `_level0`: init actions, then frame 1 and its scripts. Replaces any previous movie.
    pub fn load(&mut self, f: &GfxFile) {
        let def = Rc::new(MovieDef::new(f));
        self.steps = 0;
        self.clips.clear();
        self.queue.clear();
        self.classes.clear();
        self.def = Some(def.clone());
        self.ticks = 0;
        self.time_ms = 0.0;
        let root = self.create_clip_root();
        self.root = Some(root);
        for code in &def.init {
            self.run_code(root, code);
        }
        self.run_frame_ops(root, 1, true);
        self.run_queue();
    }

    fn create_clip_root(&mut self) -> ClipId {
        let obj = self.alloc(Class::Plain, Some(self.protos.movieclip));
        let tl = self.def.as_ref().map(|d| d.root.clone());
        self.clips.push(Clip {
            kind: Kind::Sprite,
            tl,
            char_id: 0,
            parent: None,
            name: "_level0".into(),
            depth: 0,
            children: BTreeMap::new(),
            cur: 1,
            playing: true,
            obj,
            x: 0.0,
            y: 0.0,
            xscale: 100.0,
            yscale: 100.0,
            rotation: 0.0,
            alpha: 100.0,
            visible: true,
            color_transform: None,
            from_timeline: false,
            removed: false,
            draw: Vec::new(),
            pl: PlaceState::default(),
        });
        ClipId(self.clips.len() as u32 - 1)
    }

    /// Advances the movie by one frame at its frame rate.
    pub fn tick(&mut self) {
        let Some(def) = self.def.clone() else { return };
        self.ticks += 1;
        self.steps = 0;
        self.time_ms += 1000.0 / def.frame_rate.max(1.0) as f64;
        self.host.begin_frame(self.ticks);
        let order = self.tree_order();
        for &c in &order {
            let cl = self.clip(c);
            if cl.removed || !cl.playing {
                continue;
            }
            let Some(len) = cl.tl.as_ref().map(|t| t.len()).filter(|&l| l > 1) else { continue };
            let next = if cl.cur >= len { 1 } else { cl.cur + 1 };
            self.clip_goto(c, next, None);
        }
        for &c in &order {
            if self.clip(c).removed {
                continue;
            }
            let h = self.get_member(&Value::Clip(c), "onEnterFrame");
            if self.is_function(&h)
                && let Err(e) = self.call_value(&h, Value::Clip(c), vec![], SuperCtx::default())
            {
                self.diag(format!("onEnterFrame of {}: {e}", self.clip_path(c)));
            }
        }
        self.run_queue();
    }

    /// Display list as text, one line per live clip: indentation, depth, name, character, frame and state.
    pub fn dump_tree(&self) -> String {
        fn go<H: Host>(vm: &Vm<H>, c: ClipId, lvl: usize, out: &mut String) {
            let cl = vm.clip(c);
            let total = cl.tl.as_ref().map_or(0, |t| t.len());
            out.push_str(&format!(
                "{:lvl$}{} {:?} ch{} {} f{}/{}{}{} x={} y={} a={}\n",
                "",
                cl.depth,
                cl.name,
                cl.char_id,
                match cl.kind {
                    Kind::Sprite => "Sprite",
                    Kind::Text => "Text",
                    Kind::Static => "Static",
                },
                cl.cur,
                total,
                if cl.playing { "" } else { " stopped" },
                if cl.visible { "" } else { " hidden" },
                cl.x,
                cl.y,
                cl.alpha,
                lvl = lvl * 2
            ));
            for &k in cl.children.values() {
                go(vm, k, lvl + 1, out);
            }
        }
        let mut s = String::new();
        if let Some(r) = self.root {
            go(self, r, 0, &mut s);
        }
        s
    }

    // ---- engine to movie ----

    fn root_scope(&self) -> Option<Rc<Scope>> {
        self.root.map(|r| Rc::new(Scope { entry: ScopeEntry::Clip(r), parent: None }))
    }

    /// Calls the function `name` (a variable or dotted path from `_root`) with typed arguments.
    pub fn invoke(&mut self, name: &str, args: &[Arg]) -> R<Arg> {
        let Some(root) = self.root else { return fail("no movie loaded") };
        self.steps = 0;
        let scope = self.root_scope();
        let Some((func, owner)) = self.get_var(name, &scope, &Value::Clip(root)) else { return fail(format!("no function {name}")) };
        if !self.is_function(&func) {
            return fail(format!("{name} is not a function"));
        }
        let this = if matches!(owner, Value::Undefined) { Value::Clip(root) } else { owner };
        let argv = args.iter().map(Self::from_arg).collect();
        let r = self.call_value(&func, this, argv, SuperCtx::default());
        self.run_queue();
        r.map(|v| self.to_arg(&v)).map_err(|VmError(m)| VmError(format!("{name}: {m}")))
    }

    /// Reads a variable or member path from `_root`.
    pub fn get_path(&self, path: &str) -> Option<Arg> {
        let root = self.root?;
        self.get_var(path, &self.root_scope(), &Value::Clip(root)).map(|(v, _)| self.to_arg(&v))
    }

    pub fn set_path(&mut self, path: &str, v: &Arg) {
        if let Some(root) = self.root {
            let scope = self.root_scope();
            self.set_var(path, Self::from_arg(v), &scope, root);
        }
    }

    /// Current frame of the clip at `path` (`_level0.a.b`), if it exists.
    pub fn current_frame(&self, path: &str) -> Option<u32> {
        let root = self.root?;
        match self.get_var(path, &self.root_scope(), &Value::Clip(root))? {
            (Value::Clip(c), _) => Some(self.clip(c).cur),
            _ => None,
        }
    }

    fn broadcast(&mut self, obj: &str, ev: &str, args: &[Value]) {
        self.steps = 0;
        let Some((o, _)) = self.lookup(self.global, obj) else { return };
        let Value::Object(l) = self.get_member(&o, "_listeners") else { return };
        let ls = match &self.obj(l).class {
            Class::Array(a) => a.clone(),
            _ => return,
        };
        for t in ls {
            if let Err(e) = self.call_method(&t, ev, args.to_vec()) {
                self.diag(format!("{obj}.{ev}: {e}"));
            }
        }
        self.run_queue();
    }

    pub fn key_event(&mut self, down: bool, code: u8, ascii: u8) {
        if down {
            self.keys_down.insert(code);
            self.last_key = (code, ascii);
        } else {
            self.keys_down.remove(&code);
        }
        self.broadcast("Key", if down { "onKeyDown" } else { "onKeyUp" }, &[]);
    }

    pub fn mouse_move(&mut self, x: f64, y: f64) {
        self.mouse = (x, y);
        self.broadcast("Mouse", "onMouseMove", &[]);
    }

    /// Fires a clip event handler (`onPress`, `onRelease`, `onRollOver`...) on the clip at `path`.
    pub fn fire_clip_event(&mut self, path: &str, ev: &str) -> R<()> {
        let Some(root) = self.root else { return fail("no movie loaded") };
        let Some((Value::Clip(c), _)) = self.get_var(path, &self.root_scope(), &Value::Clip(root)) else { return fail(format!("no clip {path}")) };
        let h = self.get_member(&Value::Clip(c), ev);
        self.steps = 0;
        if self.is_function(&h) {
            self.call_value(&h, Value::Clip(c), vec![], SuperCtx::default())?;
            self.run_queue();
        }
        Ok(())
    }
}
