//! `IRDS`: material records (docs/17 section 3, docs/33).
//!
//! ```text
//!  "IRDS" | 8 | "SSNI" | nrec
//!  record  key | str "unnamed" | str "0x%08x" (shader name)
//!          vertex group  : n, nvec, n x param      param   = str name | 2 | register | count | 4*count f32
//!          pixel group   : n, nvec, n x param
//!          0 | nsamp | nsamp x sampler            sampler = str name | 3 | slot | texture hash | 8 | 8 x (state, value)
//!  "ESNI" [ "PAMS" | 1 | n | nsub | n x (key, nsub x key) ]
//! ```
use crate::reader::Rd;
use ss_assets::Result;

#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub name: String,
    pub register: u32,
    pub values: Vec<[f32; 4]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sampler {
    pub name: String,
    pub slot: u32,
    pub texture: u32,
    pub states: [(u32, u32); 8],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    pub key: u32,
    pub class: String,
    pub shader: String,
    pub vs: Vec<Param>,
    pub ps: Vec<Param>,
    pub samplers: Vec<Sampler>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Substitution {
    pub key: u32,
    pub subs: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Irds {
    pub records: Vec<Record>,
    pub smap: Vec<Substitution>,
    pub nsub: u32,
}

fn params(r: &mut Rd) -> Result<Vec<Param>> {
    let (n, nvec) = (r.u32()?, r.u32()?);
    let mut out = Vec::new();
    let mut total = 0;
    for _ in 0..n {
        let name = r.str()?;
        if r.u32()? != 2 {
            return Err(ss_assets::Error { what: "param type", at: r.p });
        }
        let register = r.u32()?;
        let count = r.u32()?;
        if !(1..=2).contains(&count) {
            return Err(ss_assets::Error { what: "param count", at: r.p });
        }
        let mut values = Vec::new();
        for _ in 0..count {
            values.push([r.f32()?, r.f32()?, r.f32()?, r.f32()?]);
        }
        total += count;
        out.push(Param { name, register, values });
    }
    if total != nvec {
        return Err(ss_assets::Error { what: "group nvec", at: r.p });
    }
    Ok(out)
}

fn record(r: &mut Rd) -> Result<Record> {
    let key = r.u32()?;
    let (class, shader) = (r.str()?, r.str()?);
    let vs = params(r)?;
    let ps = params(r)?;
    if r.u32()? != 0 {
        return Err(ss_assets::Error { what: "sampler header", at: r.p });
    }
    let n = r.u32()?;
    let mut samplers = Vec::new();
    for _ in 0..n {
        let name = r.str()?;
        if r.u32()? != 3 {
            return Err(ss_assets::Error { what: "sampler type", at: r.p });
        }
        let (slot, texture) = (r.u32()?, r.u32()?);
        if r.u32()? != 8 {
            return Err(ss_assets::Error { what: "sampler state count", at: r.p });
        }
        let mut states = [(0, 0); 8];
        for s in &mut states {
            *s = (r.u32()?, r.u32()?);
        }
        samplers.push(Sampler { name, slot, texture, states });
    }
    Ok(Record { key, class, shader, vs, ps, samplers })
}

impl Irds {
    pub fn parse(d: &[u8]) -> Result<Irds> {
        let mut r = Rd::new(d);
        r.tag(b"IRDS")?;
        r.u32()?;
        r.tag(b"SSNI")?;
        let n = r.u32()?;
        let mut records = Vec::new();
        for _ in 0..n {
            records.push(record(&mut r)?);
        }
        r.tag(b"ESNI")?;
        let (mut smap, mut nsub) = (Vec::new(), 0);
        if !r.eof() {
            r.tag(b"PAMS")?;
            r.u32()?;
            let n = r.u32()?;
            if n > 0 {
                nsub = r.u32()?;
            }
            for _ in 0..n {
                let key = r.u32()?;
                let subs = (0..nsub).map(|_| r.u32()).collect::<Result<_>>()?;
                smap.push(Substitution { key, subs });
            }
            if !r.eof() {
                return Err(ss_assets::Error { what: "trailing bytes", at: r.p });
            }
        }
        Ok(Irds { records, smap, nsub })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(out: &mut Vec<u8>, t: &str) {
        out.extend((t.len() as u32 + 1).to_le_bytes());
        out.extend(t.bytes());
        out.push(0);
        out.extend(std::iter::repeat_n(0, (t.len() + 1) % 4));
    }

    fn w(out: &mut Vec<u8>, v: &[u32]) {
        v.iter().for_each(|x| out.extend(x.to_le_bytes()));
    }

    fn sample() -> Vec<u8> {
        let mut o = b"IRDS".to_vec();
        w(&mut o, &[8]);
        o.extend(b"SSNI");
        w(&mut o, &[1, 0xdead_beef]);
        s(&mut o, "unnamed");
        s(&mut o, "0x12345678");
        w(&mut o, &[1, 1]);
        s(&mut o, "tint");
        w(&mut o, &[2, 70, 1]);
        o.extend([1.0f32, 2.0, 3.0, 4.0].iter().flat_map(|f| f.to_le_bytes()));
        w(&mut o, &[0, 0, 0, 1]);
        s(&mut o, "tex");
        w(&mut o, &[3, 11, 0xaabb_ccdd, 8]);
        for (k, v) in [(0, 0), (1, 0), (2, 0), (4, 2), (5, 2), (6, 2), (7, 0xbf80_0000), (9, 4)] {
            w(&mut o, &[k, v]);
        }
        o.extend(b"ESNI");
        o.extend(b"PAMS");
        w(&mut o, &[1, 1, 2, 0xdead_beef, 7, 0]);
        o
    }

    #[test]
    fn parses_a_record_and_the_substitution_map() {
        let f = Irds::parse(&sample()).unwrap();
        let r = &f.records[0];
        assert_eq!((r.key, r.shader.as_str()), (0xdead_beef, "0x12345678"));
        assert_eq!((r.vs[0].register, r.vs[0].values[0]), (70, [1.0, 2.0, 3.0, 4.0]));
        assert!(r.ps.is_empty());
        assert_eq!((r.samplers[0].slot, r.samplers[0].texture), (11, 0xaabb_ccdd));
        let st = crate::sampler::SamplerStates::of(&r.samplers[0]).unwrap();
        assert_eq!((st.mag_filter, st.lod_bias, st.max_anisotropy), (2, -1.0, 4));
        assert_eq!((f.nsub, f.smap[0].subs.clone()), (2, vec![7, 0]));
    }

    #[test]
    fn damaged_input_is_an_error_not_a_panic() {
        let d = sample();
        let pams = d.windows(4).position(|w| w == b"PAMS").unwrap();
        for n in (0..d.len()).filter(|&n| n != pams) {
            assert!(Irds::parse(&d[..n]).is_err(), "prefix {n}");
        }
        let mut bad = d;
        bad[0] = b'X';
        assert!(Irds::parse(&bad).is_err());
    }
}
