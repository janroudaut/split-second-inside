//! Global objects and the native functions behind them.
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;

use crate::host::Host;
use crate::value::{ClipId, ObjId, Value, num_to_string, str_to_num};
use crate::vm::{Class, Obj, Protos, R, SuperCtx, Vm};

const MATH: &[&str] = &["abs", "ceil", "floor", "round", "sqrt", "sin", "cos", "tan", "atan", "atan2", "pow", "min", "max", "exp", "log", "random"];
const ARRAY: &[&str] = &["push", "pop", "shift", "unshift", "join", "slice", "concat", "reverse", "toString"];
const STRING: &[&str] = &[
    "charAt", "charCodeAt", "indexOf", "lastIndexOf", "substring", "substr", "slice", "split", "toUpperCase", "toLowerCase", "toString",
];
const MOVIECLIP: &[&str] = &[
    "gotoAndPlay", "gotoAndStop", "play", "stop", "nextFrame", "prevFrame", "attachMovie", "createEmptyMovieClip", "removeMovieClip", "unloadMovie", "swapDepths",
    "getDepth", "getNextHighestDepth", "setImageSubstitutions", "beginFill", "endFill", "lineStyle", "moveTo", "lineTo", "curveTo", "clear", "setTextFormat",
];
const GLOBAL_FNS: &[&str] = &[
    "parseInt", "parseFloat", "isNaN", "isFinite", "int", "getTimer", "random", "fscommand", "getURL", "ASSetPropFlags", "removeMovieClip", "unloadMovie",
];
const CLASSES: &[&str] = &["Object", "Function", "Array", "String", "Number", "Boolean", "MovieClip"];
const KEYS: &[(&str, f64)] = &[
    ("BACKSPACE", 8.0), ("TAB", 9.0), ("ENTER", 13.0), ("SHIFT", 16.0), ("CONTROL", 17.0), ("ESCAPE", 27.0), ("SPACE", 32.0), ("PGUP", 33.0), ("PGDN", 34.0),
    ("END", 35.0), ("HOME", 36.0), ("LEFT", 37.0), ("UP", 38.0), ("RIGHT", 39.0), ("DOWN", 40.0), ("INSERT", 45.0), ("DELETE", 46.0),
];

fn arg(a: &[Value], i: usize) -> Value {
    a.get(i).cloned().unwrap_or_default()
}

impl<H: Host> Vm<H> {
    pub fn new(host: H) -> Vm<H> {
        let mut objs = Vec::new();
        let mk = |objs: &mut Vec<Obj>, proto: Option<ObjId>| {
            objs.push(Obj { class: Class::Plain, props: HashMap::new(), proto });
            ObjId(objs.len() as u32 - 1)
        };
        let object = mk(&mut objs, None);
        let protos = Protos {
            object,
            function: mk(&mut objs, Some(object)),
            array: mk(&mut objs, Some(object)),
            string: mk(&mut objs, Some(object)),
            number: mk(&mut objs, Some(object)),
            boolean: mk(&mut objs, Some(object)),
            movieclip: mk(&mut objs, Some(object)),
        };
        let global = mk(&mut objs, Some(object));
        let mut vm = Vm {
            host,
            objs,
            clips: Vec::new(),
            global,
            protos,
            def: None,
            root: None,
            queue: VecDeque::new(),
            global_regs: Default::default(),
            classes: HashMap::new(),
            keys_down: HashSet::new(),
            last_key: (0, 0),
            mouse: (0.0, 0.0),
            rng: 0x2545_F491_4F6C_DD1D,
            depth: 0,
            steps: 0,
            running: None,
            op_hits: vec![0; 256],
            ticks: 0,
            time_ms: 0.0,
            diag: Vec::new(),
        };
        vm.install();
        vm
    }

    fn native(&mut self, name: &'static str) -> Value {
        Value::Object(self.alloc(Class::Native(name), Some(self.protos.function)))
    }

    fn put(&mut self, target: ObjId, prop: &str, v: Value) {
        self.obj_mut(target).props.insert(prop.into(), v);
    }

    fn methods(&mut self, target: ObjId, class: &'static str, names: &[&'static str]) {
        for n in names {
            let full: &'static str = Box::leak(format!("{class}.{n}").into_boxed_str());
            let f = self.native(full);
            self.put(target, n, f);
        }
    }

    fn broadcaster(&mut self, name: &'static str) -> ObjId {
        let o = self.new_object();
        let l = self.new_array(vec![]);
        self.put(o, "_listeners", Value::Object(l));
        self.methods(o, name, &["addListener", "removeListener"]);
        let g = self.global;
        self.put(g, name, Value::Object(o));
        o
    }

    fn install(&mut self) {
        let g = self.global;
        let p = self.protos;
        self.put(g, "_global", Value::Object(g));
        self.put(g, "NaN", Value::Num(f64::NAN));
        self.put(g, "Infinity", Value::Num(f64::INFINITY));
        for (c, proto) in CLASSES.iter().zip([p.object, p.function, p.array, p.string, p.number, p.boolean, p.movieclip]) {
            let f = self.native(c);
            self.put(proto, "constructor", f.clone());
            if let Value::Object(fid) = f {
                self.put(fid, "prototype", Value::Object(proto));
            }
            self.put(g, c, f);
        }
        for n in GLOBAL_FNS {
            let f = self.native(n);
            self.put(g, n, f);
        }
        self.methods(p.object, "Object.prototype", &["hasOwnProperty", "toString", "valueOf"]);
        self.methods(p.function, "Function.prototype", &["call", "apply"]);
        self.methods(p.array, "Array", ARRAY);
        self.methods(p.string, "String", STRING);
        self.methods(p.number, "Number", &["toString"]);
        self.methods(p.boolean, "Boolean", &["toString"]);
        self.methods(p.movieclip, "MovieClip", MOVIECLIP);
        if let Some((Value::Object(o), _)) = self.lookup(g, "Object") {
            self.methods(o, "Object", &["registerClass"]);
        }
        if let Some((Value::Object(o), _)) = self.lookup(g, "String") {
            self.methods(o, "String", &["fromCharCode"]);
        }
        let m = self.new_object();
        self.methods(m, "Math", MATH);
        for (k, v) in [("PI", std::f64::consts::PI), ("E", std::f64::consts::E), ("SQRT2", std::f64::consts::SQRT_2)] {
            self.put(m, k, Value::Num(v));
        }
        self.put(g, "Math", Value::Object(m));
        let k = self.broadcaster("Key");
        self.methods(k, "Key", &["isDown", "getCode", "getAscii"]);
        for (n, v) in KEYS {
            self.put(k, n, Value::Num(*v));
        }
        self.broadcaster("Mouse");
        let s = self.broadcaster("Selection");
        self.methods(s, "Selection", &["setFocus", "getFocus"]);
        let geom = self.new_object();
        let ct = self.native("flash.geom.ColorTransform");
        self.put(geom, "ColorTransform", ct);
        let tr = self.native("flash.geom.Transform");
        self.put(geom, "Transform", tr);
        let display = self.new_object();
        let bd = self.native("flash.display.BitmapData");
        if let Value::Object(b) = bd {
            self.methods(b, "flash.display.BitmapData", &["loadBitmap"]);
        }
        self.put(display, "BitmapData", bd);
        let fl = self.new_object();
        self.put(fl, "geom", Value::Object(geom));
        self.put(fl, "display", Value::Object(display));
        self.put(g, "flash", Value::Object(fl));
    }

    fn rand(&mut self) -> f64 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        (x >> 11) as f64 / (1u64 << 53) as f64
    }

    fn clip_arg(&self, v: &Value) -> Option<ClipId> {
        if let Value::Clip(c) = v { Some(*c) } else { None }
    }

    fn array_of(&self, v: &Value) -> Option<ObjId> {
        match v {
            Value::Object(id) if matches!(self.obj(*id).class, Class::Array(_)) => Some(*id),
            _ => None,
        }
    }

    fn arr(&self, id: ObjId) -> &Vec<Value> {
        match &self.obj(id).class {
            Class::Array(a) => a,
            _ => unreachable!("array_of checked the class"),
        }
    }

    fn arr_mut(&mut self, id: ObjId) -> &mut Vec<Value> {
        match &mut self.obj_mut(id).class {
            Class::Array(a) => a,
            _ => unreachable!("array_of checked the class"),
        }
    }

    fn slice_range(len: usize, a: &[Value], vm: &Self, i: usize, j: usize) -> (usize, usize) {
        let idx = |v: Option<&Value>, d: usize| -> usize {
            match v {
                None | Some(Value::Undefined) => d,
                Some(v) => {
                    let n = vm.to_num(v);
                    let n = if n.is_nan() { 0.0 } else { n.trunc() };
                    if n < 0.0 { (len as f64 + n).max(0.0) as usize } else { (n as usize).min(len) }
                }
            }
        };
        let s = idx(a.get(i), 0);
        let e = idx(a.get(j), len);
        (s, e.max(s))
    }

    pub(crate) fn call_native(&mut self, name: &'static str, this: Value, a: Vec<Value>, is_new: bool) -> R<Value> {
        let num = |vm: &Self, i: usize| vm.to_num(&arg(&a, i));
        let ret = |n: f64| Ok(Value::Num(n));
        Ok(match name {
            "Object" => match arg(&a, 0) {
                v @ Value::Object(_) => v,
                _ => Value::Object(self.new_object()),
            },
            "Array" => match a.as_slice() {
                [Value::Num(n)] => Value::Object(self.new_array(vec![Value::Undefined; *n as usize])),
                _ => Value::Object(self.new_array(a)),
            },
            "String" => Value::Str(if a.is_empty() { "".into() } else { self.to_str(&a[0]) }),
            "Number" => Value::Num(if a.is_empty() { 0.0 } else { num(self, 0) }),
            "Boolean" => Value::Bool(self.to_bool(&arg(&a, 0))),
            "Function" | "MovieClip" => Value::Undefined,
            "flash.geom.ColorTransform" => {
                let o = self.new_object();
                for (i, (k, d)) in [("redMultiplier", 1.0), ("greenMultiplier", 1.0), ("blueMultiplier", 1.0), ("alphaMultiplier", 1.0), ("redOffset", 0.0), ("greenOffset", 0.0), ("blueOffset", 0.0), ("alphaOffset", 0.0)].into_iter().enumerate() {
                    let v = a.get(i).map_or(d, |v| self.to_num(v));
                    self.put(o, k, Value::Num(v));
                }
                Value::Object(o)
            }
            "flash.geom.Transform" => {
                let o = self.new_object();
                self.put(o, "movieClip", arg(&a, 0));
                Value::Object(o)
            }
            "flash.display.BitmapData.loadBitmap" => {
                let link = self.to_str(&arg(&a, 0));
                match self.def.as_ref().and_then(|d| d.images.get(&*link).copied()) {
                    Some((w, h)) => {
                        let o = self.new_object();
                        self.put(o, "linkage", Value::Str(link));
                        self.put(o, "width", Value::Num(w as f64));
                        self.put(o, "height", Value::Num(h as f64));
                        Value::Object(o)
                    }
                    None => Value::Null,
                }
            }
            "Object.prototype.hasOwnProperty" => {
                let k = self.to_str(&arg(&a, 0));
                match this {
                    Value::Object(id) => Value::Bool(self.obj(id).props.contains_key(&*k)),
                    _ => Value::Bool(false),
                }
            }
            "Object.prototype.toString" | "Array.toString" | "String.toString" | "Number.toString" | "Boolean.toString" if !matches!(this, Value::Num(_)) || a.is_empty() => {
                Value::Str(self.to_str(&this))
            }
            "Number.toString" => {
                let r = num(self, 0) as u32;
                let n = self.to_num(&this);
                if (2..=36).contains(&r) && n.fract() == 0.0 && n.abs() < 9e15 {
                    let (mut v, neg) = (n.abs() as u64, n < 0.0);
                    let mut s = Vec::new();
                    while v > 0 || s.is_empty() {
                        s.push(std::char::from_digit((v % r as u64) as u32, r).unwrap_or('0'));
                        v /= r as u64;
                    }
                    if neg {
                        s.push('-');
                    }
                    Value::Str(s.iter().rev().collect::<String>().into())
                } else {
                    Value::Str(num_to_string(n).into())
                }
            }
            "Object.prototype.valueOf" => this,
            "Function.prototype.call" => {
                let rest = a.get(1..).unwrap_or(&[]).to_vec();
                self.call_value(&this, arg(&a, 0), rest, SuperCtx::default())?
            }
            "Function.prototype.apply" => {
                let rest = self.array_of(&arg(&a, 1)).map(|i| self.arr(i).clone()).unwrap_or_default();
                self.call_value(&this, arg(&a, 0), rest, SuperCtx::default())?
            }
            "Object.registerClass" => {
                let link = self.to_str(&arg(&a, 0));
                let ch = self.def.as_ref().and_then(|d| d.exports.get(&*link).copied());
                match ch {
                    Some(ch) => {
                        let c = arg(&a, 1);
                        if matches!(c, Value::Null | Value::Undefined) {
                            self.classes.remove(&ch);
                        } else {
                            self.classes.insert(ch, c);
                        }
                        Value::Bool(true)
                    }
                    None => {
                        self.diag(format!("registerClass: no export named {link}"));
                        Value::Bool(false)
                    }
                }
            }
            "ASSetPropFlags" => Value::Undefined,
            "fscommand" => {
                let (c, x) = (self.to_str(&arg(&a, 0)), self.to_str(&arg(&a, 1)));
                self.emit_url(&format!("FSCommand:{c}"), &x);
                Value::Undefined
            }
            "getURL" => {
                let (u, t) = (self.to_str(&arg(&a, 0)), self.to_str(&arg(&a, 1)));
                self.emit_url(&u, &t);
                Value::Undefined
            }
            "getTimer" => Value::Num(self.time_ms.floor()),
            "random" => {
                let n = num(self, 0);
                Value::Num((self.rand() * n.max(0.0)).floor())
            }
            "parseInt" => {
                let s = self.to_str(&arg(&a, 0));
                let t = s.trim();
                let (neg, t) = match t.strip_prefix('-') {
                    Some(r) => (true, r),
                    None => (false, t.strip_prefix('+').unwrap_or(t)),
                };
                let mut radix = if a.len() > 1 { num(self, 1) as u32 } else { 0 };
                let mut t = t;
                if (radix == 0 || radix == 16) && (t.starts_with("0x") || t.starts_with("0X")) {
                    t = &t[2..];
                    radix = 16;
                }
                let radix = if radix == 0 { 10 } else { radix };
                let end = t.find(|c: char| !c.is_digit(radix)).unwrap_or(t.len());
                match i64::from_str_radix(&t[..end], radix) {
                    Ok(v) if radix >= 2 => Value::Num(if neg { -(v as f64) } else { v as f64 }),
                    _ => Value::Num(f64::NAN),
                }
            }
            "parseFloat" => {
                let s = self.to_str(&arg(&a, 0));
                let t = s.trim();
                let end = (0..=t.len()).rev().find(|&i| t.is_char_boundary(i) && i > 0 && t[..i].parse::<f64>().is_ok() && !t[..i].ends_with(['e', 'E'])).unwrap_or(0);
                Value::Num(if end == 0 { f64::NAN } else { str_to_num(&t[..end]) })
            }
            "isNaN" => Value::Bool(num(self, 0).is_nan()),
            "isFinite" => Value::Bool(num(self, 0).is_finite()),
            "int" => Value::Num(if num(self, 0).is_finite() { num(self, 0).trunc() } else { 0.0 }),
            "removeMovieClip" | "unloadMovie" => {
                let t = arg(&a, 0);
                let c = match (&t, self.root) {
                    (Value::Str(s), Some(r)) => self.get_var(s, &None, &Value::Clip(r)).map(|x| x.0).and_then(|v| self.clip_arg(&v)),
                    _ => self.clip_arg(&t),
                };
                if let Some(c) = c {
                    self.remove_clip(c);
                }
                Value::Undefined
            }
            "Math.abs" => return ret(num(self, 0).abs()),
            "Math.ceil" => return ret(num(self, 0).ceil()),
            "Math.floor" => return ret(num(self, 0).floor()),
            "Math.round" => return ret((num(self, 0) + 0.5).floor()),
            "Math.sqrt" => return ret(num(self, 0).sqrt()),
            "Math.sin" => return ret(num(self, 0).sin()),
            "Math.cos" => return ret(num(self, 0).cos()),
            "Math.tan" => return ret(num(self, 0).tan()),
            "Math.atan" => return ret(num(self, 0).atan()),
            "Math.atan2" => return ret(num(self, 0).atan2(num(self, 1))),
            "Math.pow" => return ret(num(self, 0).powf(num(self, 1))),
            "Math.exp" => return ret(num(self, 0).exp()),
            "Math.log" => return ret(num(self, 0).ln()),
            "Math.min" | "Math.max" => {
                let (x, y) = (num(self, 0), num(self, 1));
                return ret(if x.is_nan() || y.is_nan() { f64::NAN } else if name == "Math.min" { x.min(y) } else { x.max(y) });
            }
            "Math.random" => Value::Num(self.rand()),
            "Key.addListener" | "Mouse.addListener" | "Selection.addListener" | "Key.removeListener" | "Mouse.removeListener" | "Selection.removeListener" => {
                if let Value::Object(l) = self.get_member(&this, "_listeners") {
                    let add = name.ends_with("addListener");
                    let item = arg(&a, 0);
                    let v = self.arr_mut(l);
                    v.retain(|x| x != &item);
                    if add {
                        v.push(item);
                    }
                    return Ok(Value::Bool(true));
                }
                Value::Bool(false)
            }
            "Key.isDown" => Value::Bool(self.keys_down.contains(&(num(self, 0) as u8))),
            "Key.getCode" => Value::Num(self.last_key.0 as f64),
            "Key.getAscii" => Value::Num(self.last_key.1 as f64),
            "Selection.setFocus" => Value::Bool(true),
            "Selection.getFocus" => Value::Null,
            "String.fromCharCode" => Value::Str(a.iter().filter_map(|v| char::from_u32(self.to_num(v) as u32)).collect::<String>().into()),
            n if n.starts_with("String.") => self.string_method(&n[7..], &this, &a),
            n if n.starts_with("Array.") => self.array_method(&n[6..], &this, a),
            n if n.starts_with("MovieClip.") => self.clip_method(&n[10..], &this, a),
            _ => {
                let _ = is_new;
                self.diag(format!("native {name} is not implemented"));
                Value::Undefined
            }
        })
    }

    fn string_method(&mut self, m: &str, this: &Value, a: &[Value]) -> Value {
        let s: Vec<char> = self.to_str(this).chars().collect();
        let n = |vm: &Self, i: usize| vm.to_num(&arg(a, i));
        let text = |v: &[char]| Value::Str(v.iter().collect::<String>().into());
        match m {
            "charAt" => {
                let i = n(self, 0);
                text(if i >= 0.0 { s.get(i as usize..=i as usize).unwrap_or(&[]) } else { &[] })
            }
            "charCodeAt" => {
                let i = n(self, 0);
                Value::Num(if i >= 0.0 { s.get(i as usize).map_or(f64::NAN, |c| *c as u32 as f64) } else { f64::NAN })
            }
            "indexOf" | "lastIndexOf" => {
                let pat: Vec<char> = self.to_str(&arg(a, 0)).chars().collect();
                let hit = |i: &usize| s[*i..].starts_with(&pat);
                let r = if m == "indexOf" {
                    let from = if a.len() > 1 { n(self, 1).max(0.0) as usize } else { 0 };
                    (from..=s.len()).find(hit)
                } else {
                    (0..=s.len()).rev().find(hit)
                };
                Value::Num(r.map_or(-1.0, |i| i as f64))
            }
            "substring" => {
                let c = |x: f64| if x.is_nan() { 0 } else { x.clamp(0.0, s.len() as f64) as usize };
                let (x, y) = (c(n(self, 0)), if a.len() > 1 { c(n(self, 1)) } else { s.len() });
                text(&s[x.min(y)..x.max(y)])
            }
            "substr" => {
                let st = n(self, 0);
                let st = if st < 0.0 { (s.len() as f64 + st).max(0.0) } else { st.min(s.len() as f64) } as usize;
                let len = if a.len() > 1 { n(self, 1).max(0.0) as usize } else { s.len() };
                text(&s[st..(st + len).min(s.len())])
            }
            "slice" => {
                let (x, y) = Self::slice_range(s.len(), a, self, 0, 1);
                text(&s[x..y])
            }
            "split" => {
                let sep = self.to_str(&arg(a, 0));
                let whole: String = s.iter().collect();
                let parts: Vec<Value> = if sep.is_empty() { s.iter().map(|c| Value::str(&c.to_string())).collect() } else { whole.split(&*sep).map(Value::str).collect() };
                Value::Object(self.new_array(parts))
            }
            "toUpperCase" => Value::str(&s.iter().collect::<String>().to_uppercase()),
            "toLowerCase" => Value::str(&s.iter().collect::<String>().to_lowercase()),
            _ => {
                self.diag(format!("String.{m} is not implemented"));
                Value::Undefined
            }
        }
    }

    fn array_method(&mut self, m: &str, this: &Value, a: Vec<Value>) -> Value {
        let Some(id) = self.array_of(this) else { return Value::Undefined };
        match m {
            "push" => {
                self.arr_mut(id).extend(a);
                Value::Num(self.arr(id).len() as f64)
            }
            "pop" => self.arr_mut(id).pop().unwrap_or_default(),
            "shift" => {
                let v = self.arr_mut(id);
                if v.is_empty() { Value::Undefined } else { v.remove(0) }
            }
            "unshift" => {
                let v = self.arr_mut(id);
                v.splice(0..0, a);
                Value::Num(v.len() as f64)
            }
            "join" => {
                let sep = if a.is_empty() { ",".into() } else { self.to_str(&a[0]) };
                let parts: Vec<Rc<str>> = self.arr(id).clone().iter().map(|v| self.to_str(v)).collect();
                Value::str(&parts.join(&sep))
            }
            "slice" => {
                let (x, y) = Self::slice_range(self.arr(id).len(), &a, self, 0, 1);
                let v = self.arr(id)[x..y].to_vec();
                Value::Object(self.new_array(v))
            }
            "concat" => {
                let mut v = self.arr(id).clone();
                for x in a {
                    match self.array_of(&x) {
                        Some(o) => v.extend(self.arr(o).clone()),
                        None => v.push(x),
                    }
                }
                Value::Object(self.new_array(v))
            }
            "reverse" => {
                self.arr_mut(id).reverse();
                this.clone()
            }
            _ => Value::Str(self.to_str(this)),
        }
    }

    fn clip_method(&mut self, m: &str, this: &Value, a: Vec<Value>) -> Value {
        let Some(c) = self.clip_arg(this) else { return Value::Undefined };
        match m {
            "gotoAndPlay" | "gotoAndStop" => {
                self.goto_value(c, &arg(&a, 0), 0, Some(m == "gotoAndPlay"));
                Value::Undefined
            }
            "play" | "stop" => {
                self.clip_set_playing(c, m == "play");
                Value::Undefined
            }
            "nextFrame" | "prevFrame" => {
                let cur = self.clip(c).cur;
                self.clip_goto(c, if m == "nextFrame" { cur + 1 } else { cur.saturating_sub(1) }, Some(false));
                Value::Undefined
            }
            "attachMovie" => {
                let link = self.to_str(&arg(&a, 0));
                let name = self.to_str(&arg(&a, 1));
                let depth = self.to_num(&arg(&a, 2)) as i32;
                let ch = self.def.as_ref().and_then(|d| d.exports.get(&*link).copied());
                let Some(ch) = ch else {
                    self.diag(format!("attachMovie: no export named {link}"));
                    return Value::Undefined;
                };
                let init = if let Value::Object(i) = arg(&a, 3) { Some(i) } else { None };
                Value::Clip(self.create_clip(Some(c), depth, Some(ch), &name, false, &Default::default(), init))
            }
            "createEmptyMovieClip" => {
                let name = self.to_str(&arg(&a, 0));
                let depth = self.to_num(&arg(&a, 1)) as i32;
                Value::Clip(self.create_clip(Some(c), depth, None, &name, false, &Default::default(), None))
            }
            "removeMovieClip" | "unloadMovie" => {
                self.remove_clip(c);
                Value::Undefined
            }
            "swapDepths" => {
                let other = match arg(&a, 0) {
                    Value::Clip(o) => Some(o),
                    v => {
                        let d = self.to_num(&v) as i32;
                        self.clip(c).parent.and_then(|p| self.clip(p).children.get(&d).copied()).or_else(|| {
                            self.relocate(c, d);
                            None
                        })
                    }
                };
                if let (Some(o), Some(p)) = (other, self.clip(c).parent) {
                    let (dc, d_o) = (self.clip(c).depth, self.clip(o).depth);
                    let ch = &mut self.clip_mut(p).children;
                    ch.insert(d_o, c);
                    ch.insert(dc, o);
                    self.clip_mut(c).depth = d_o;
                    self.clip_mut(o).depth = dc;
                }
                Value::Undefined
            }
            "getDepth" => Value::Num(self.clip(c).depth as f64),
            "getNextHighestDepth" => Value::Num(self.clip(c).children.keys().next_back().map_or(0, |d| (d + 1).max(0)) as f64),
            "setTextFormat" => Value::Undefined,
            "setImageSubstitutions" => {
                self.set_member(this, "_imageSubstitutions", arg(&a, 0));
                Value::Undefined
            }
            _ => {
                let args: Vec<f64> = a.iter().map(|v| self.to_num(v)).collect();
                self.clip_mut(c).draw.push((m.to_string(), args));
                Value::Undefined
            }
        }
    }

    fn relocate(&mut self, c: ClipId, d: i32) {
        if let Some(p) = self.clip(c).parent {
            let old = self.clip(c).depth;
            let ch = &mut self.clip_mut(p).children;
            ch.remove(&old);
            ch.insert(d, c);
            self.clip_mut(c).depth = d;
        }
    }
}
