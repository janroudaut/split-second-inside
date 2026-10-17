//! The stack machine: one `exec` per action range.
use std::rc::Rc;

use ss_gfx_formats::{ActionData, PushValue};

use crate::def::Code;
use crate::host::{Arg, Host};
use crate::value::{ClipId, ObjId, Value, to_int32};
use crate::vm::{Class, FuncDef, R, Scope, ScriptFn, SuperCtx, Vm, fail};

pub struct Frame {
    pub code: Rc<Code>,
    pub pool: Rc<Vec<Rc<str>>>,
    pub stack: Vec<Value>,
    pub scope: Option<Rc<Scope>>,
    pub this: Value,
    pub clip: ClipId,
    pub locals: Option<ObjId>,
    pub v2: bool,
    pub regs: Vec<Value>,
}

impl Frame {
    #[allow(clippy::too_many_arguments)]
    pub fn new(code: Rc<Code>, pool: Rc<Vec<Rc<str>>>, scope: Option<Rc<Scope>>, this: Value, clip: ClipId, locals: Option<ObjId>, v2: bool, regs: Vec<Value>) -> Frame {
        Frame { code, pool, stack: Vec::new(), scope, this, clip, locals, v2, regs }
    }
}

const PROPS: [&str; 22] = [
    "_x", "_y", "_xscale", "_yscale", "_currentframe", "_totalframes", "_alpha", "_visible", "_width", "_height", "_rotation", "_target", "_framesloaded",
    "_name", "_droptarget", "_url", "_highquality", "_focusrect", "_soundbuftime", "_quality", "_xmouse", "_ymouse",
];

impl<H: Host> Vm<H> {
    fn reg(&self, f: &Frame, n: u8) -> Value {
        if f.v2 { f.regs.get(n as usize).cloned().unwrap_or_default() } else { self.global_regs[n as usize % 4].clone() }
    }

    fn set_reg(&mut self, f: &mut Frame, n: u8, v: Value) {
        if f.v2 {
            if let Some(slot) = f.regs.get_mut(n as usize) {
                *slot = v;
            }
        } else {
            self.global_regs[n as usize % 4] = v;
        }
    }

    fn jump(&self, code: &Code, pc: usize, delta: i16) -> R<usize> {
        let t = code.next_offset(pc) as i64 + delta as i64;
        match code.by_offset.get(&(t as u32)) {
            Some(i) if t >= 0 => Ok(*i),
            _ => fail(format!("jump to {t:#x} is not an action boundary")),
        }
    }

    fn target_of(&self, f: &Frame, v: &Value) -> Option<ClipId> {
        match v {
            Value::Clip(c) => Some(*c),
            Value::Str(s) if s.is_empty() => Some(f.clip),
            Value::Str(s) => match self.get_var(s, &f.scope, &Value::Clip(f.clip)) {
                Some((Value::Clip(c), _)) => Some(c),
                _ => None,
            },
            _ => None,
        }
    }

    pub(crate) fn emit_url(&mut self, url: &str, target: &str) {
        match url.strip_prefix("FSCommand:") {
            Some("PlaySound") => self.host.play_sound(target),
            Some(c) => self.host.fs_command(c, target),
            None => self.host.get_url(url, target),
        }
    }

    pub(crate) fn make_function(&mut self, f: &Frame, def: FuncDef) -> Value {
        let sf = ScriptFn { def: Rc::new(def), code: f.code.clone(), scope: f.scope.clone(), pool: f.pool.clone(), clip: f.clip };
        let fid = self.alloc(Class::Script(Rc::new(sf)), Some(self.protos.function));
        let proto = self.new_object();
        self.obj_mut(proto).props.insert("constructor".into(), Value::Object(fid));
        self.obj_mut(fid).props.insert("prototype".into(), Value::Object(proto));
        Value::Object(fid)
    }

    /// Runs actions `start..end` of the frame's block; returns the `Return` value.
    pub(crate) fn exec(&mut self, f: &mut Frame, start: usize, end: usize) -> R<Value> {
        let code = f.code.clone();
        let end = end.min(code.actions.len());
        let mut pc = start;
        macro_rules! pop {
            () => {
                f.stack.pop().unwrap_or_default()
            };
        }
        macro_rules! push {
            ($v:expr) => {{
                let v = $v;
                f.stack.push(v)
            }};
        }
        macro_rules! num2 {
            ($op:expr) => {{
                let b = self.to_num(&pop!());
                let a = self.to_num(&pop!());
                push!(Value::Num($op(a, b)));
            }};
        }
        macro_rules! int2 {
            ($op:expr) => {{
                let b = to_int32(self.to_num(&pop!()));
                let a = to_int32(self.to_num(&pop!()));
                push!(Value::Num($op(a, b) as f64));
            }};
        }
        while pc < end {
            self.step()?;
            let a = &code.actions[pc];
            self.op_hits[a.code as usize] += 1;
            let mut next = pc + 1;
            match a.code {
                0x00 => break,
                0x06 => self.clip_set_playing(f.clip, true),
                0x07 => self.clip_set_playing(f.clip, false),
                0x0b => num2!(|a, b| a - b),
                0x0c => num2!(|a, b| a * b),
                0x0d => num2!(|a, b| a / b),
                0x3f => num2!(|a: f64, b: f64| a % b),
                0x12 => {
                    let v = pop!();
                    push!(Value::Bool(!self.to_bool(&v)));
                }
                0x17 => {
                    pop!();
                }
                0x1c => {
                    let n = self.to_str(&pop!());
                    let v = self.get_var(&n, &f.scope, &f.this).map_or(Value::Undefined, |x| x.0);
                    push!(v);
                }
                0x1d => {
                    let v = pop!();
                    let n = self.to_str(&pop!());
                    self.set_var(&n, v, &f.scope, f.clip);
                }
                0x22 => {
                    let i = self.to_num(&pop!()) as usize;
                    let t = pop!();
                    let v = match (self.target_of(f, &t), PROPS.get(i)) {
                        (Some(c), Some(n)) => self.get_member(&Value::Clip(c), n),
                        _ => Value::Undefined,
                    };
                    push!(v);
                }
                0x23 => {
                    let v = pop!();
                    let i = self.to_num(&pop!()) as usize;
                    let t = pop!();
                    if let (Some(c), Some(n)) = (self.target_of(f, &t), PROPS.get(i)) {
                        self.clip_set(c, n, v);
                    }
                }
                0x26 => {
                    let m = self.to_str(&pop!());
                    self.host.trace(&m);
                }
                0x34 => push!(Value::Num(self.time_ms.floor())),
                0x3a => {
                    let n = self.to_str(&pop!());
                    let o = pop!();
                    if let Value::Object(id) = o {
                        self.obj_mut(id).props.remove(&*n);
                    }
                    push!(Value::Bool(true));
                }
                0x3c => {
                    let v = pop!();
                    let n = self.to_str(&pop!());
                    match f.locals {
                        Some(l) => {
                            self.obj_mut(l).props.insert(n, v);
                        }
                        None => self.set_member(&Value::Clip(f.clip), &n, v),
                    }
                }
                0x41 => {
                    let n = self.to_str(&pop!());
                    match f.locals {
                        Some(l) => {
                            self.obj_mut(l).props.entry(n).or_default();
                        }
                        None => {
                            if self.find_member(&Value::Clip(f.clip), &n).is_none() {
                                self.set_member(&Value::Clip(f.clip), &n, Value::Undefined);
                            }
                        }
                    }
                }
                0x3d => {
                    let name = self.to_str(&pop!());
                    let n = self.to_num(&pop!()) as usize;
                    let args: Vec<Value> = (0..n).map(|_| pop!()).collect();
                    let found = self.get_var(&name, &f.scope, &f.this);
                    let r = match found {
                        Some((func, owner)) if self.is_function(&func) => self.call_value(&func, owner, args, SuperCtx::default())?,
                        _ => {
                            let ext: Vec<Arg> = args.iter().map(|v| self.to_arg(v)).collect();
                            match self.host.call_external(&name, &ext) {
                                Some(r) => Self::from_arg(&r),
                                None => {
                                    self.diag(format!("call of undefined function {name}"));
                                    Value::Undefined
                                }
                            }
                        }
                    };
                    push!(r);
                }
                0x3e => return Ok(pop!()),
                0x40 | 0x53 => {
                    let name = pop!();
                    let obj = if a.code == 0x53 { Some(pop!()) } else { None };
                    let n = self.to_num(&pop!()) as usize;
                    let args: Vec<Value> = (0..n).map(|_| pop!()).collect();
                    let class = match obj {
                        None => {
                            let nm = self.to_str(&name);
                            self.get_var(&nm, &f.scope, &f.this).map_or(Value::Undefined, |x| x.0)
                        }
                        Some(o) if matches!(name, Value::Undefined | Value::Null) => o,
                        Some(o) => {
                            let nm = self.to_str(&name);
                            self.get_member(&o, &nm)
                        }
                    };
                    let r = if self.is_function(&class) {
                        self.construct(&class, args)?
                    } else {
                        self.diag(format!("new of a non-function {}", self.to_str(&name)));
                        Value::Undefined
                    };
                    push!(r);
                }
                0x42 => {
                    let n = self.to_num(&pop!()) as usize;
                    let items: Vec<Value> = (0..n).map(|_| pop!()).collect();
                    push!(Value::Object(self.new_array(items)));
                }
                0x43 => {
                    let n = self.to_num(&pop!()) as usize;
                    let o = self.new_object();
                    for _ in 0..n {
                        let v = pop!();
                        let k = self.to_str(&pop!());
                        self.obj_mut(o).props.insert(k, v);
                    }
                    push!(Value::Object(o));
                }
                0x44 => {
                    let v = pop!();
                    push!(Value::str(self.type_of(&v)));
                }
                0x47 => {
                    let b = pop!();
                    let a = pop!();
                    let is_str = |v: &Value| matches!(v, Value::Str(_) | Value::Object(_) | Value::Clip(_));
                    if is_str(&a) || is_str(&b) {
                        let s = format!("{}{}", self.to_str(&a), self.to_str(&b));
                        push!(Value::Str(s.into()));
                    } else {
                        push!(Value::Num(self.to_num(&a) + self.to_num(&b)));
                    }
                }
                0x48 | 0x67 => {
                    let y = pop!();
                    let x = pop!();
                    let ord = match (&x, &y) {
                        (Value::Str(p), Value::Str(q)) => Some(p.cmp(q)),
                        _ => self.to_num(&x).partial_cmp(&self.to_num(&y)),
                    };
                    let want = if a.code == 0x48 { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater };
                    push!(Value::Bool(ord == Some(want)));
                }
                0x49 => {
                    let b = pop!();
                    let a = pop!();
                    push!(Value::Bool(self.loose_eq(&a, &b)));
                }
                0x66 => {
                    let b = pop!();
                    let a = pop!();
                    push!(Value::Bool(self.strict_eq(&a, &b)));
                }
                0x4b => {
                    let v = pop!();
                    push!(Value::Str(self.to_str(&v)));
                }
                0x4c => {
                    let v = f.stack.last().cloned().unwrap_or_default();
                    push!(v);
                }
                0x4d => {
                    let n = f.stack.len();
                    if n >= 2 {
                        f.stack.swap(n - 1, n - 2);
                    }
                }
                0x4e => {
                    let n = self.to_str(&pop!());
                    let o = pop!();
                    push!(self.get_member(&o, &n));
                }
                0x4f => {
                    let v = pop!();
                    let n = self.to_str(&pop!());
                    let o = pop!();
                    self.set_member(&o, &n, v);
                }
                0x50 | 0x51 => {
                    let v = self.to_num(&pop!());
                    push!(Value::Num(if a.code == 0x50 { v + 1.0 } else { v - 1.0 }));
                }
                0x52 => {
                    let name = pop!();
                    let obj = pop!();
                    let n = self.to_num(&pop!()) as usize;
                    let args: Vec<Value> = (0..n).map(|_| pop!()).collect();
                    let nm = if matches!(name, Value::Undefined | Value::Null) { "".into() } else { self.to_str(&name) };
                    let r = if matches!(obj, Value::Undefined | Value::Null) {
                        self.diag(format!("{nm}() called on {} at {:#x}", self.type_of(&obj), a.offset));
                        Value::Undefined
                    } else {
                        self.call_method(&obj, &nm, args)?
                    };
                    push!(r);
                }
                0x54 => {
                    let c = pop!();
                    let o = pop!();
                    let r = self.instance_of(&o, &c);
                    push!(Value::Bool(r));
                }
                0x60 => int2!(|a, b| a & b),
                0x61 => int2!(|a, b| a | b),
                0x62 => int2!(|a, b| a ^ b),
                0x63 => int2!(|a: i32, b: i32| a.wrapping_shl(b as u32 & 31)),
                0x64 => int2!(|a: i32, b: i32| a.wrapping_shr(b as u32 & 31)),
                0x65 => int2!(|a: i32, b: i32| (a as u32).wrapping_shr(b as u32 & 31)),
                0x69 => {
                    let sup = pop!();
                    let sub = pop!();
                    if let (Value::Object(sub), Value::Object(_)) = (&sub, &sup) {
                        let sp = match self.get_member(&sup, "prototype") {
                            Value::Object(p) => Some(p),
                            _ => None,
                        };
                        let np = self.alloc(Class::Plain, sp);
                        self.obj_mut(np).props.insert("constructor".into(), sup.clone());
                        self.obj_mut(np).props.insert("__constructor__".into(), sup.clone());
                        self.obj_mut(*sub).props.insert("prototype".into(), Value::Object(np));
                    }
                }
                0x81 => {
                    if let ActionData::GotoFrame(n) = a.data {
                        self.clip_goto(f.clip, n as u32 + 1, None);
                    }
                }
                0x83 => {
                    if let ActionData::GetUrl { url, target } = &a.data {
                        self.emit_url(url, target);
                    }
                }
                0x87 => {
                    if let ActionData::StoreRegister(n) = a.data {
                        let v = f.stack.last().cloned().unwrap_or_default();
                        self.set_reg(f, n, v);
                    }
                }
                0x88 => {
                    if let ActionData::ConstantPool(p) = &a.data {
                        f.pool = Rc::new(p.iter().map(|s| Rc::from(s.as_str())).collect());
                    }
                }
                0x8c => {
                    if let ActionData::GotoLabel(l) = &a.data {
                        match self.clip_label(f.clip, l) {
                            Some(n) => self.clip_goto(f.clip, n, None),
                            None => self.diag(format!("GotoLabel {l}: no such label")),
                        }
                    }
                }
                0x9f => {
                    if let ActionData::GotoFrame2 { flags, scene_bias } = &a.data {
                        let fr = pop!();
                        let bias = scene_bias.unwrap_or(0) as u32;
                        let play = flags & 1 != 0;
                        let (path, fr) = match &fr {
                            Value::Str(s) => match s.rsplit_once(':') {
                                Some((p, l)) => (Some(p.to_string()), Value::str(l)),
                                None => (None, fr.clone()),
                            },
                            _ => (None, fr.clone()),
                        };
                        let target = match path {
                            Some(p) => self.target_of(f, &Value::str(&p)),
                            None => Some(f.clip),
                        };
                        if let Some(t) = target {
                            self.goto_value(t, &fr, bias, Some(play));
                        }
                    }
                }
                0x8e | 0x9b => {
                    let (name, params, v2, reg_count, flags, size): (String, Vec<(u8, String)>, bool, u8, u16, u16) = match &a.data {
                        ActionData::DefineFunction { name, params, code_size } => (name.clone(), params.iter().map(|p| (0, p.clone())).collect(), false, 0, 0, *code_size),
                        ActionData::DefineFunction2 { name, params, register_count, flags, code_size } => (name.clone(), params.clone(), true, *register_count, *flags, *code_size),
                        _ => return fail("malformed function record"),
                    };
                    let t = code.next_offset(pc) + size as u32;
                    let Some(&after) = code.by_offset.get(&t) else { return fail(format!("function body end {t:#x} is not an action boundary")) };
                    let def = FuncDef {
                        name: name.as_str().into(),
                        params: params.into_iter().map(|(r, n)| (r, Rc::from(n.as_str()))).collect(),
                        reg_count,
                        flags,
                        v2,
                        start: pc + 1,
                        end: after,
                    };
                    let func = self.make_function(f, def);
                    if name.is_empty() {
                        push!(func);
                    } else {
                        self.set_var(&name, func, &f.scope, f.clip);
                    }
                    next = after;
                }
                0x96 => {
                    if let ActionData::Push(vals) = &a.data {
                        for v in vals {
                            let v = match v {
                                PushValue::Str(s) => Value::str(s),
                                PushValue::Float(x) => Value::Num(*x as f64),
                                PushValue::Null => Value::Null,
                                PushValue::Undefined => Value::Undefined,
                                PushValue::Register(n) => self.reg(f, *n),
                                PushValue::Bool(b) => Value::Bool(*b),
                                PushValue::Double(d) => Value::Num(*d),
                                PushValue::Int(i) => Value::Num(*i as f64),
                                PushValue::Constant(i) => match f.pool.get(*i as usize) {
                                    Some(s) => Value::Str(s.clone()),
                                    None => {
                                        self.diag(format!("constant {i} outside the pool"));
                                        Value::Undefined
                                    }
                                },
                            };
                            push!(v);
                        }
                    }
                }
                0x99 => {
                    if let ActionData::Jump(d) = a.data {
                        next = self.jump(&code, pc, d)?;
                    }
                }
                0x9d => {
                    if let ActionData::If(d) = a.data {
                        let c = pop!();
                        if self.to_bool(&c) {
                            next = self.jump(&code, pc, d)?;
                        }
                    }
                }
                0x9a => {
                    let target = self.to_str(&pop!());
                    let url = self.to_str(&pop!());
                    self.emit_url(&url, &target);
                }
                c => return fail(format!("unsupported opcode {c:#04x} ({})", a.mnemonic())),
            }
            pc = next;
        }
        Ok(Value::Undefined)
    }

    pub(crate) fn instance_of(&self, o: &Value, c: &Value) -> bool {
        let Value::Object(mut cur) = *o else { return false };
        let Some((Value::Object(p), _)) = self.find_member(c, "prototype") else { return false };
        for _ in 0..64 {
            match self.obj(cur).proto {
                Some(x) if x == p => return true,
                Some(x) => cur = x,
                None => return false,
            }
        }
        false
    }
}
