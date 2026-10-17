//! Heap, member access, variable lookup and the call machinery.
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;

use crate::def::{Code, MovieDef};
use crate::host::{Arg, Host};
use crate::value::{ClipId, ObjId, Value, num_to_string, str_to_num};

#[derive(Debug, Clone, PartialEq)]
pub struct VmError(pub String);

impl std::fmt::Display for VmError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for VmError {}

pub type R<T> = Result<T, VmError>;

pub fn fail<T>(m: impl Into<String>) -> R<T> {
    Err(VmError(m.into()))
}

pub struct FuncDef {
    pub name: Rc<str>,
    /// (register, name); register 0 means a local variable.
    pub params: Vec<(u8, Rc<str>)>,
    pub reg_count: u8,
    pub flags: u16,
    pub v2: bool,
    /// Action index range of the body in the defining block.
    pub start: usize,
    pub end: usize,
}

pub struct ScriptFn {
    pub def: Rc<FuncDef>,
    pub code: Rc<Code>,
    pub scope: Option<Rc<Scope>>,
    pub pool: Rc<Vec<Rc<str>>>,
    pub clip: ClipId,
}

pub enum ScopeEntry {
    Obj(ObjId),
    Clip(ClipId),
}

pub struct Scope {
    pub entry: ScopeEntry,
    pub parent: Option<Rc<Scope>>,
}

pub enum Class {
    Plain,
    /// Local variables of one function call: not a `this` for calls found on it.
    Activation,
    Array(Vec<Value>),
    Script(Rc<ScriptFn>),
    Native(&'static str),
    /// `super`: members are looked up from `proto`, calls as a function run `ctor`.
    Super { this: Value, proto: Option<ObjId>, ctor: Value },
}

pub struct Obj {
    pub class: Class,
    pub props: HashMap<Rc<str>, Value>,
    pub proto: Option<ObjId>,
}

/// What `super` means for one call.
#[derive(Clone, Default)]
pub struct SuperCtx {
    pub proto: Option<ObjId>,
    pub ctor: Value,
}

#[derive(Clone, Copy)]
pub struct Protos {
    pub object: ObjId,
    pub function: ObjId,
    pub array: ObjId,
    pub string: ObjId,
    pub number: ObjId,
    pub boolean: ObjId,
    pub movieclip: ObjId,
}

pub struct Vm<H: Host> {
    pub host: H,
    pub(crate) objs: Vec<Obj>,
    pub(crate) clips: Vec<crate::clip::Clip>,
    pub(crate) global: ObjId,
    pub(crate) protos: Protos,
    pub(crate) def: Option<Rc<MovieDef>>,
    pub(crate) root: Option<ClipId>,
    pub(crate) queue: VecDeque<(ClipId, Rc<Code>)>,
    pub(crate) global_regs: [Value; 4],
    pub(crate) classes: HashMap<u16, Value>,
    pub(crate) keys_down: HashSet<u8>,
    pub(crate) last_key: (u8, u8),
    pub(crate) mouse: (f64, f64),
    pub(crate) rng: u64,
    pub(crate) depth: u32,
    pub(crate) steps: u64,
    pub(crate) running: Option<ClipId>,
    pub(crate) op_hits: Vec<u64>,
    pub ticks: u32,
    pub time_ms: f64,
    /// Non-fatal problems met while running: aborted scripts, unresolved calls.
    pub diag: Vec<String>,
}

/// String at 0xc40900 of the exe.
const GFX_VERSION: &str = "2.2.64";
const MAX_DEPTH: u32 = 128;
const MAX_STEPS: u64 = 5_000_000;

impl<H: Host> Vm<H> {
    pub(crate) fn alloc(&mut self, class: Class, proto: Option<ObjId>) -> ObjId {
        self.objs.push(Obj { class, props: HashMap::new(), proto });
        ObjId(self.objs.len() as u32 - 1)
    }

    pub fn new_object(&mut self) -> ObjId {
        self.alloc(Class::Plain, Some(self.protos.object))
    }

    pub fn new_array(&mut self, v: Vec<Value>) -> ObjId {
        self.alloc(Class::Array(v), Some(self.protos.array))
    }

    pub(crate) fn obj(&self, id: ObjId) -> &Obj {
        &self.objs[id.0 as usize]
    }

    pub(crate) fn obj_mut(&mut self, id: ObjId) -> &mut Obj {
        &mut self.objs[id.0 as usize]
    }

    pub(crate) fn diag(&mut self, m: impl Into<String>) {
        if self.diag.len() < 10_000 {
            let m: String = m.into();
            let at = self.running.map_or(String::new(), |c| format!(" [{}]", self.clip_path(c)));
            self.diag.push(m + &at);
        }
    }

    pub fn is_function(&self, v: &Value) -> bool {
        matches!(v, Value::Object(id) if matches!(self.obj(*id).class, Class::Script(_) | Class::Native(_) | Class::Super { .. }))
    }

    /// Executions per opcode since creation.
    pub fn opcode_hits(&self) -> &[u64] {
        &self.op_hits
    }

    pub(crate) fn step(&mut self) -> R<()> {
        self.steps += 1;
        if self.steps > MAX_STEPS {
            return fail("step budget exhausted");
        }
        Ok(())
    }

    // ---- conversions ----

    pub fn to_str(&self, v: &Value) -> Rc<str> {
        match v {
            Value::Undefined => "undefined".into(),
            Value::Null => "null".into(),
            Value::Bool(b) => if *b { "true" } else { "false" }.into(),
            Value::Num(n) => num_to_string(*n).into(),
            Value::Str(s) => s.clone(),
            Value::Clip(c) => self.clip_path(*c).into(),
            Value::Object(id) => match &self.obj(*id).class {
                Class::Array(a) => a.iter().map(|x| if matches!(x, Value::Undefined | Value::Null) { "".into() } else { self.to_str(x) }).collect::<Vec<Rc<str>>>().join(",").into(),
                Class::Script(_) | Class::Native(_) | Class::Super { .. } => "[type Function]".into(),
                Class::Plain | Class::Activation => "[object Object]".into(),
            },
        }
    }

    pub fn to_num(&self, v: &Value) -> f64 {
        match v {
            Value::Undefined => f64::NAN,
            Value::Null => 0.0,
            Value::Bool(b) => *b as u8 as f64,
            Value::Num(n) => *n,
            Value::Str(s) => str_to_num(s),
            Value::Clip(_) | Value::Object(_) => f64::NAN,
        }
    }

    pub fn to_bool(&self, v: &Value) -> bool {
        match v {
            Value::Undefined | Value::Null => false,
            Value::Bool(b) => *b,
            Value::Num(n) => *n != 0.0 && !n.is_nan(),
            Value::Str(s) => !s.is_empty(),
            Value::Clip(_) | Value::Object(_) => true,
        }
    }

    pub fn type_of(&self, v: &Value) -> &'static str {
        match v {
            Value::Undefined => "undefined",
            Value::Null => "null",
            Value::Bool(_) => "boolean",
            Value::Num(_) => "number",
            Value::Str(_) => "string",
            Value::Clip(_) => "movieclip",
            Value::Object(_) if self.is_function(v) => "function",
            Value::Object(_) => "object",
        }
    }

    pub fn to_arg(&self, v: &Value) -> Arg {
        match v {
            Value::Undefined | Value::Object(_) | Value::Clip(_) => Arg::Undefined,
            Value::Null => Arg::Null,
            Value::Bool(b) => Arg::Bool(*b),
            Value::Num(n) => Arg::Num(*n),
            Value::Str(s) => Arg::Str(s.to_string()),
        }
    }

    pub fn from_arg(a: &Arg) -> Value {
        match a {
            Arg::Undefined => Value::Undefined,
            Arg::Null => Value::Null,
            Arg::Bool(b) => Value::Bool(*b),
            Arg::Num(n) => Value::Num(*n),
            Arg::Str(s) => Value::str(s),
        }
    }

    pub(crate) fn loose_eq(&self, a: &Value, b: &Value) -> bool {
        use Value::*;
        match (a, b) {
            (Undefined | Null, Undefined | Null) => true,
            (Num(x), Num(y)) => x == y,
            (Str(x), Str(y)) => x == y,
            (Bool(x), Bool(y)) => x == y,
            (Object(x), Object(y)) => x == y,
            (Clip(x), Clip(y)) => x == y,
            (Undefined | Null, _) | (_, Undefined | Null) => false,
            (Bool(x), o) => self.loose_eq(&Num(*x as u8 as f64), o),
            (o, Bool(y)) => self.loose_eq(o, &Num(*y as u8 as f64)),
            (Num(x), Str(s)) | (Str(s), Num(x)) => *x == str_to_num(s),
            (Object(_) | Clip(_), Str(_) | Num(_)) => self.loose_eq(&Value::Str(self.to_str(a)), b),
            (Str(_) | Num(_), Object(_) | Clip(_)) => self.loose_eq(a, &Value::Str(self.to_str(b))),
            _ => false,
        }
    }

    pub(crate) fn strict_eq(&self, a: &Value, b: &Value) -> bool {
        use Value::*;
        match (a, b) {
            (Undefined, Undefined) | (Null, Null) => true,
            (Num(x), Num(y)) => x == y,
            (Str(x), Str(y)) => x == y,
            (Bool(x), Bool(y)) => x == y,
            (Object(x), Object(y)) => x == y,
            (Clip(x), Clip(y)) => x == y,
            _ => false,
        }
    }

    // ---- members ----

    pub(crate) fn lookup(&self, id: ObjId, name: &str) -> Option<(Value, Option<ObjId>)> {
        let mut cur = Some(id);
        let mut hops = 0;
        while let Some(i) = cur {
            let o = self.obj(i);
            if name == "__proto__" {
                return o.proto.map(|p| (Value::Object(p), None));
            }
            if hops == 0 {
                match &o.class {
                    Class::Array(v) => {
                        if name == "length" {
                            return Some((Value::Num(v.len() as f64), None));
                        }
                        if let Ok(ix) = name.parse::<usize>() {
                            return v.get(ix).cloned().map(|x| (x, None));
                        }
                    }
                    Class::Super { proto, .. } => return proto.and_then(|p| self.lookup(p, name)),
                    _ => {}
                }
            }
            if let Some(v) = o.props.get(name) {
                return Some((v.clone(), Some(i)));
            }
            cur = o.proto;
            hops += 1;
            if hops > 64 {
                break;
            }
        }
        None
    }

    /// Value and the object of the prototype chain that holds it (for `super`).
    pub(crate) fn find_member(&self, base: &Value, name: &str) -> Option<(Value, Option<ObjId>)> {
        match base {
            Value::Object(id) => self.lookup(*id, name),
            Value::Str(s) if name == "length" => Some((Value::Num(s.chars().count() as f64), None)),
            Value::Str(_) => self.lookup(self.protos.string, name),
            Value::Num(_) => self.lookup(self.protos.number, name),
            Value::Bool(_) => self.lookup(self.protos.boolean, name),
            Value::Clip(c) => self.clip_member(*c, name),
            Value::Undefined | Value::Null => None,
        }
    }

    pub fn get_member(&self, base: &Value, name: &str) -> Value {
        self.find_member(base, name).map_or(Value::Undefined, |x| x.0)
    }

    pub fn set_member(&mut self, base: &Value, name: &str, v: Value) {
        match base {
            Value::Object(id) => {
                if *id == self.global && name == "gfxExtensions" {
                    // The exe defines `_global.gfxVersion` while the extensions are on (function 0x976830).
                    let on = self.to_bool(&v);
                    let g = self.obj_mut(self.global);
                    if on {
                        g.props.insert("gfxVersion".into(), Value::str(GFX_VERSION));
                    } else {
                        g.props.remove("gfxVersion");
                    }
                }
                let o = self.obj_mut(*id);
                if name == "__proto__" {
                    o.proto = if let Value::Object(p) = v { Some(p) } else { None };
                    return;
                }
                match &mut o.class {
                    Class::Array(a) => {
                        if name == "length" {
                            let n = match v {
                                Value::Num(n) if n >= 0.0 => n as usize,
                                _ => 0,
                            };
                            a.resize(n, Value::Undefined);
                            return;
                        }
                        if let Ok(ix) = name.parse::<usize>() {
                            if ix >= a.len() {
                                a.resize(ix + 1, Value::Undefined);
                            }
                            a[ix] = v;
                            return;
                        }
                    }
                    Class::Super { .. } => return,
                    _ => {}
                }
                let owner = if name == "colorTransform" { o.props.get("movieClip").cloned() } else { None };
                o.props.insert(name.into(), v.clone());
                if let Some(Value::Clip(c)) = owner {
                    self.set_color_transform(c, &v);
                }
            }
            Value::Clip(c) => self.clip_set(*c, name, v),
            _ => {}
        }
    }

    fn set_color_transform(&mut self, c: ClipId, ct: &Value) {
        let get = |vm: &Self, k: &str, d: f64| match vm.get_member(ct, k) {
            Value::Undefined => d,
            v => vm.to_num(&v),
        };
        let mut t = [get(self, "redMultiplier", 1.0), get(self, "greenMultiplier", 1.0), get(self, "blueMultiplier", 1.0), get(self, "alphaMultiplier", 1.0), get(self, "redOffset", 0.0), get(self, "greenOffset", 0.0), get(self, "blueOffset", 0.0), get(self, "alphaOffset", 0.0)];
        // ColorTransform.rgb is a setter in Flash: multipliers 0, offsets from the colour.
        if let Value::Num(rgb) = self.get_member(ct, "rgb") {
            let rgb = rgb as u32;
            t[..3].fill(0.0);
            t[4..7].copy_from_slice(&[(rgb >> 16 & 255) as f64, (rgb >> 8 & 255) as f64, (rgb & 255) as f64]);
        }
        self.clip_mut(c).color_transform = Some(t);
    }

    // ---- variables ----

    fn scope_find(&self, e: &ScopeEntry, name: &str) -> Option<(Value, Option<ObjId>)> {
        match e {
            ScopeEntry::Obj(o) => self.lookup(*o, name),
            ScopeEntry::Clip(c) => self.clip_member(*c, name),
        }
    }

    fn scope_raw(e: &ScopeEntry) -> Value {
        match e {
            ScopeEntry::Obj(o) => Value::Object(*o),
            ScopeEntry::Clip(c) => Value::Clip(*c),
        }
    }

    fn scope_value(&self, e: &ScopeEntry) -> Value {
        match e {
            ScopeEntry::Obj(o) if matches!(self.obj(*o).class, Class::Activation) => Value::Undefined,
            _ => Self::scope_raw(e),
        }
    }

    /// Value of a variable and the scope object it was found on (the `this` of a plain call).
    pub(crate) fn lookup_var(&self, name: &str, scope: &Option<Rc<Scope>>, this: &Value) -> Option<(Value, Value)> {
        if name == "this" {
            return Some((this.clone(), Value::Undefined));
        }
        let mut s = scope.as_ref();
        while let Some(sc) = s {
            if let Some((v, _)) = self.scope_find(&sc.entry, name) {
                return Some((v, self.scope_value(&sc.entry)));
            }
            s = sc.parent.as_ref();
        }
        self.lookup(self.global, name).map(|(v, _)| (v, Value::Undefined))
    }

    pub(crate) fn get_var(&self, name: &str, scope: &Option<Rc<Scope>>, this: &Value) -> Option<(Value, Value)> {
        if name.contains(['.', '/', ':']) {
            let mut parts = name.split(['.', '/', ':']).filter(|p| !p.is_empty());
            let first = parts.next()?;
            let (mut cur, mut owner) = self.lookup_var(first, scope, this)?;
            for p in parts {
                owner = cur.clone();
                cur = if p == ".." { self.get_member(&cur, "_parent") } else { self.find_member(&cur, p)?.0 };
            }
            return Some((cur, owner));
        }
        self.lookup_var(name, scope, this)
    }

    pub(crate) fn set_var(&mut self, name: &str, v: Value, scope: &Option<Rc<Scope>>, clip: ClipId) {
        if name.contains(['.', '/', ':']) {
            let (head, last) = name.rsplit_once(['.', '/', ':']).unwrap();
            if let Some((owner, _)) = self.get_var(head, scope, &Value::Clip(clip)) {
                self.set_member(&owner, last, v);
            }
            return;
        }
        let mut s = scope.as_ref();
        while let Some(sc) = s {
            let own = match &sc.entry {
                ScopeEntry::Obj(o) => self.obj(*o).props.contains_key(name),
                ScopeEntry::Clip(c) => self.clip_member(*c, name).is_some(),
            };
            if own {
                let target = Self::scope_raw(&sc.entry);
                self.set_member(&target, name, v);
                return;
            }
            s = sc.parent.as_ref();
        }
        self.set_member(&Value::Clip(clip), name, v);
    }

    // ---- calls ----

    pub fn call_value(&mut self, func: &Value, this: Value, args: Vec<Value>, sup: SuperCtx) -> R<Value> {
        let Value::Object(id) = func else {
            self.diag(format!("call of a non-function ({})", self.type_of(func)));
            return Ok(Value::Undefined);
        };
        enum K {
            S(Rc<ScriptFn>),
            N(&'static str),
            Sup(Value, Value),
            No,
        }
        let k = match &self.obj(*id).class {
            Class::Script(s) => K::S(s.clone()),
            Class::Native(n) => K::N(n),
            Class::Super { this, ctor, .. } => K::Sup(this.clone(), ctor.clone()),
            _ => K::No,
        };
        match k {
            K::S(s) => self.call_script(&s, this, args, sup),
            K::N(n) => self.call_native(n, this, args, false),
            K::Sup(t, c) => {
                self.call_value(&c, t, args, SuperCtx::default())?;
                Ok(Value::Undefined)
            }
            K::No => {
                self.diag("call of a non-function (object)");
                Ok(Value::Undefined)
            }
        }
    }

    pub(crate) fn make_super(&mut self, this: &Value, sup: &SuperCtx) -> Value {
        let o = self.alloc(Class::Super { this: this.clone(), proto: sup.proto, ctor: sup.ctor.clone() }, None);
        Value::Object(o)
    }

    fn call_script(&mut self, sf: &Rc<ScriptFn>, this: Value, args: Vec<Value>, sup: SuperCtx) -> R<Value> {
        use crate::interp::Frame;
        if self.depth >= MAX_DEPTH {
            return fail(format!("call depth limit reached in {}", sf.def.name));
        }
        let d = &sf.def;
        let locals = self.alloc(Class::Activation, None);
        let mut regs = Vec::new();
        if d.v2 {
            regs = vec![Value::Undefined; (d.reg_count as usize).max(1)];
            let mut next = 1usize;
            let mut put = |regs: &mut Vec<Value>, v: Value| {
                if next < regs.len() {
                    regs[next] = v;
                }
                next += 1;
            };
            let f = d.flags;
            if f & 0x01 != 0 {
                put(&mut regs, this.clone());
            }
            let args_obj = Value::Object(self.new_array(args.clone()));
            if f & 0x04 != 0 {
                put(&mut regs, args_obj);
            } else if f & 0x08 == 0 {
                self.obj_mut(locals).props.insert("arguments".into(), args_obj);
            }
            if f & 0x10 != 0 {
                let s = self.make_super(&this, &sup);
                put(&mut regs, s);
            } else if f & 0x20 == 0 {
                let s = self.make_super(&this, &sup);
                self.obj_mut(locals).props.insert("super".into(), s);
            }
            if f & 0x40 != 0 {
                let r = self.root.map_or(Value::Undefined, Value::Clip);
                put(&mut regs, r);
            }
            if f & 0x80 != 0 {
                let p = self.get_member(&this, "_parent");
                put(&mut regs, p);
            }
            if f & 0x100 != 0 {
                put(&mut regs, Value::Object(self.global));
            }
            for (i, (r, n)) in d.params.iter().enumerate() {
                let a = args.get(i).cloned().unwrap_or_default();
                if *r != 0 {
                    if let Some(slot) = regs.get_mut(*r as usize) {
                        *slot = a;
                    }
                } else {
                    self.obj_mut(locals).props.insert(n.clone(), a);
                }
            }
        } else {
            let args_obj = Value::Object(self.new_array(args.clone()));
            let sup_obj = self.make_super(&this, &sup);
            let l = self.obj_mut(locals);
            l.props.insert("arguments".into(), args_obj);
            l.props.insert("super".into(), sup_obj);
            for (i, (_, n)) in d.params.iter().enumerate() {
                l.props.insert(n.clone(), args.get(i).cloned().unwrap_or_default());
            }
        }
        let scope = Some(Rc::new(Scope { entry: ScopeEntry::Obj(locals), parent: sf.scope.clone() }));
        let mut fr = Frame::new(sf.code.clone(), sf.pool.clone(), scope, this, sf.clip, Some(locals), d.v2, regs);
        self.depth += 1;
        let r = self.exec(&mut fr, d.start, d.end);
        self.depth -= 1;
        r
    }

    /// `new f(args)`: scripts get a fresh object whose `__proto__` is `f.prototype`.
    pub fn construct(&mut self, f: &Value, args: Vec<Value>) -> R<Value> {
        let Value::Object(fid) = f else {
            self.diag("new of a non-function");
            return Ok(Value::Undefined);
        };
        if let Class::Native(n) = self.obj(*fid).class {
            return self.call_native(n, Value::Undefined, args, true);
        }
        let proto = match self.lookup(*fid, "prototype") {
            Some((Value::Object(p), _)) => Some(p),
            _ => Some(self.protos.object),
        };
        let o = self.alloc(Class::Plain, proto);
        let sup = self.ctor_super(proto);
        let r = self.call_value(f, Value::Object(o), args, sup)?;
        Ok(if matches!(r, Value::Object(_)) { r } else { Value::Object(o) })
    }

    pub(crate) fn ctor_super(&self, proto: Option<ObjId>) -> SuperCtx {
        let sp = proto.and_then(|p| self.obj(p).proto);
        let ctor = proto.and_then(|p| self.lookup(p, "__constructor__")).map_or(Value::Undefined, |x| x.0);
        SuperCtx { proto: sp, ctor }
    }

    pub fn call_method(&mut self, base: &Value, name: &str, args: Vec<Value>) -> R<Value> {
        if name.is_empty() {
            return self.call_value(base, Value::Undefined, args, SuperCtx::default());
        }
        if let Value::Object(id) = base
            && let Class::Super { this, proto, .. } = &self.obj(*id).class
        {
            let (this, proto) = (this.clone(), *proto);
            return match proto.and_then(|p| self.lookup(p, name)) {
                Some((f, holder)) => {
                    let sup = SuperCtx { proto: holder.and_then(|h| self.obj(h).proto), ctor: Value::Undefined };
                    self.call_value(&f, this, args, sup)
                }
                None => Ok(Value::Undefined),
            };
        }
        match self.find_member(base, name) {
            Some((f, holder)) if self.is_function(&f) => {
                let sup = SuperCtx { proto: holder.and_then(|h| self.obj(h).proto), ctor: Value::Undefined };
                self.call_value(&f, base.clone(), args, sup)
            }
            Some(_) => {
                self.diag(format!("method {name} is not a function"));
                Ok(Value::Undefined)
            }
            None => {
                self.diag(format!("method {name} not found on {}", self.type_of(base)));
                Ok(Value::Undefined)
            }
        }
    }
}
