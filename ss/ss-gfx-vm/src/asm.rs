//! Test-only assembler: action blocks and a minimal GFX writer, to run hand-written bytecode.
use ss_gfx_formats::{GfxFile, mnemonic};

pub enum P<'a> {
    S(&'a str),
    I(i32),
    D(f64),
    B(bool),
    Null,
    Undef,
    R(u8),
    C(u8),
}

#[derive(Default, Clone)]
pub struct A(pub Vec<u8>);

fn code_of(name: &str) -> u8 {
    (0..=255u8).find(|c| mnemonic(*c) == Some(name)).unwrap_or_else(|| panic!("no opcode {name}"))
}

fn cstr(v: &mut Vec<u8>, s: &str) {
    v.extend_from_slice(s.as_bytes());
    v.push(0);
}

impl A {
    pub fn new() -> A {
        A::default()
    }

    pub fn op(mut self, name: &str) -> A {
        self.0.push(code_of(name));
        self
    }

    pub fn rec(mut self, name: &str, body: &[u8]) -> A {
        self.0.push(code_of(name));
        self.0.extend_from_slice(&(body.len() as u16).to_le_bytes());
        self.0.extend_from_slice(body);
        self
    }

    pub fn push(self, vals: &[P]) -> A {
        let mut b = Vec::new();
        for v in vals {
            match v {
                P::S(s) => {
                    b.push(0);
                    cstr(&mut b, s);
                }
                P::I(i) => {
                    b.push(7);
                    b.extend_from_slice(&i.to_le_bytes());
                }
                P::D(d) => {
                    b.push(6);
                    let bits = d.to_bits();
                    b.extend_from_slice(&(bits as u32).to_le_bytes());
                    b.extend_from_slice(&((bits >> 32) as u32).to_le_bytes());
                }
                P::B(x) => b.extend_from_slice(&[5, *x as u8]),
                P::Null => b.push(2),
                P::Undef => b.push(3),
                P::R(r) => b.extend_from_slice(&[4, *r]),
                P::C(c) => b.extend_from_slice(&[8, *c]),
            }
        }
        self.rec("Push", &b)
    }

    pub fn s(self, s: &str) -> A {
        self.push(&[P::S(s)])
    }

    pub fn n(self, n: f64) -> A {
        self.push(&[P::D(n)])
    }

    pub fn pool(self, strs: &[&str]) -> A {
        let mut b = (strs.len() as u16).to_le_bytes().to_vec();
        for s in strs {
            cstr(&mut b, s);
        }
        self.rec("ConstantPool", &b)
    }

    pub fn jump(self, name: &str, delta: i16) -> A {
        self.rec(name, &delta.to_le_bytes())
    }

    pub fn reg(self, r: u8) -> A {
        self.rec("StoreRegister", &[r])
    }

    pub fn label(self, l: &str) -> A {
        let mut b = Vec::new();
        cstr(&mut b, l);
        self.rec("GotoLabel", &b)
    }

    pub fn geturl(self, url: &str, target: &str) -> A {
        let mut b = Vec::new();
        cstr(&mut b, url);
        cstr(&mut b, target);
        self.rec("GetURL", &b)
    }

    pub fn goto_frame(self, zero_based: u16) -> A {
        self.rec("GotoFrame", &zero_based.to_le_bytes())
    }

    pub fn func(mut self, name: &str, params: &[&str], body: A) -> A {
        let mut b = Vec::new();
        cstr(&mut b, name);
        b.extend_from_slice(&(params.len() as u16).to_le_bytes());
        for p in params {
            cstr(&mut b, p);
        }
        b.extend_from_slice(&(body.0.len() as u16).to_le_bytes());
        self = self.rec("DefineFunction", &b);
        self.0.extend(body.0);
        self
    }

    pub fn func2(mut self, name: &str, params: &[(u8, &str)], regs: u8, flags: u16, body: A) -> A {
        let mut b = Vec::new();
        cstr(&mut b, name);
        b.extend_from_slice(&(params.len() as u16).to_le_bytes());
        b.push(regs);
        b.extend_from_slice(&flags.to_le_bytes());
        for (r, p) in params {
            b.push(*r);
            cstr(&mut b, p);
        }
        b.extend_from_slice(&(body.0.len() as u16).to_le_bytes());
        self = self.rec("DefineFunction2", &b);
        self.0.extend(body.0);
        self
    }

    pub fn var(self, name: &str) -> A {
        self.s(name).op("GetVariable")
    }

    pub fn member(self, name: &str) -> A {
        self.s(name).op("GetMember")
    }

    pub fn set_var(self, name: &str, value: A) -> A {
        let mut a = self.s(name);
        a.0.extend(value.0);
        a.op("SetVariable")
    }

    pub fn set_member(self, object: A, name: &str, value: A) -> A {
        let mut a = self;
        a.0.extend(object.0);
        a = a.s(name);
        a.0.extend(value.0);
        a.op("SetMember")
    }

    /// `object.name(args)`: arguments pushed last first, then their count, the object and the name.
    pub fn mcall(self, object: A, name: &str, args: &[P]) -> A {
        let mut a = self;
        for v in args.iter().rev() {
            a = a.push(std::slice::from_ref(v));
        }
        a = a.push(&[P::I(args.len() as i32)]);
        a.0.extend(object.0);
        a.s(name).op("CallMethod")
    }

    /// `trace(<top of stack>)`.
    pub fn trace(self) -> A {
        self.op("Trace")
    }

    pub fn call_fn(self, name: &str, args: &[P]) -> A {
        // args are pushed last first
        let mut a = self;
        for v in args.iter().rev() {
            a = a.push(std::slice::from_ref(v));
        }
        a.push(&[P::I(args.len() as i32), P::S(name)]).op("CallFunction")
    }
}

fn tag(code: u16, body: &[u8]) -> Vec<u8> {
    let mut v = Vec::new();
    v.extend_from_slice(&((code << 6) | 63).to_le_bytes());
    v.extend_from_slice(&(body.len() as u32).to_le_bytes());
    v.extend_from_slice(body);
    v
}

pub fn do_action(a: &A) -> Vec<u8> {
    let mut b = a.0.clone();
    b.push(0);
    tag(12, &b)
}

pub fn show_frame() -> Vec<u8> {
    tag(1, &[])
}

pub fn frame_label(l: &str) -> Vec<u8> {
    let mut b = Vec::new();
    cstr(&mut b, l);
    tag(43, &b)
}

pub fn remove(depth: u16) -> Vec<u8> {
    tag(28, &depth.to_le_bytes())
}

/// `PlaceObject2` with a character (and optional name) or a move.
pub fn place(depth: u16, ch: Option<u16>, name: Option<&str>, is_move: bool) -> Vec<u8> {
    let mut flags = 0u8;
    let mut b = vec![0u8];
    b.extend_from_slice(&depth.to_le_bytes());
    if let Some(c) = ch {
        flags |= 2;
        b.extend_from_slice(&c.to_le_bytes());
    }
    if let Some(n) = name {
        flags |= 0x20;
        cstr(&mut b, n);
    }
    if is_move {
        flags |= 1;
    }
    b[0] = flags;
    tag(26, &b)
}

pub fn sprite(id: u16, frames: u16, tags: &[Vec<u8>]) -> Vec<u8> {
    let mut b = id.to_le_bytes().to_vec();
    b.extend_from_slice(&frames.to_le_bytes());
    for t in tags {
        b.extend_from_slice(t);
    }
    b.extend_from_slice(&[0, 0]);
    tag(39, &b)
}

pub fn export(id: u16, name: &str) -> Vec<u8> {
    let mut b = 1u16.to_le_bytes().to_vec();
    b.extend_from_slice(&id.to_le_bytes());
    cstr(&mut b, name);
    tag(56, &b)
}

pub fn init_action(sprite: u16, a: &A) -> Vec<u8> {
    let mut b = sprite.to_le_bytes().to_vec();
    b.extend_from_slice(&a.0);
    b.push(0);
    tag(59, &b)
}

/// A whole movie at 30 fps from top-level tags.
pub fn movie(tags: &[Vec<u8>]) -> GfxFile {
    let mut body = vec![0u8];
    body.extend_from_slice(&[0x00, 0x1e]);
    body.extend_from_slice(&1u16.to_le_bytes());
    for t in tags {
        body.extend_from_slice(t);
    }
    body.extend_from_slice(&[0, 0]);
    let mut f = b"GFX\x08".to_vec();
    f.extend_from_slice(&((body.len() + 8) as u32).to_le_bytes());
    f.extend_from_slice(&body);
    GfxFile::parse(&f).expect("assembled movie parses")
}

/// A one-frame movie whose only script is `a`.
pub fn script(a: &A) -> GfxFile {
    movie(&[do_action(a), show_frame()])
}
