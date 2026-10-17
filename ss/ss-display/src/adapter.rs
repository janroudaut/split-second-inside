use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Discrete,
    Integrated,
    Virtual,
    Cpu,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Api {
    Vulkan,
    Dx12,
    Metal,
    Gl,
    WebGpu,
    Other,
}

#[derive(Clone, Debug)]
pub struct AdapterDesc {
    pub name: String,
    pub vendor: u32,
    pub kind: Kind,
    pub api: Api,
    pub driver: String,
    pub surface_ok: bool,
}

impl AdapterDesc {
    /// Software rasterisers are sometimes reported as `Other`.
    fn effective_kind(&self) -> Kind {
        let n = self.name.to_ascii_lowercase();
        if ["llvmpipe", "softpipe", "swiftshader", "microsoft basic render"].iter().any(|s| n.contains(s)) { Kind::Cpu } else { self.kind }
    }

    fn rank(&self) -> (u8, u8) {
        let k = match self.effective_kind() {
            Kind::Discrete => 0,
            Kind::Integrated => 1,
            Kind::Virtual => 2,
            Kind::Other => 3,
            Kind::Cpu => 4,
        };
        // [?] DX12 over Vulkan on Windows is a guess; the two never coexist with Metal.
        let a = match self.api {
            Api::Metal => 0,
            Api::Dx12 => 1,
            Api::Vulkan => 2,
            Api::WebGpu => 3,
            Api::Gl => 4,
            Api::Other => 5,
        };
        (k, a)
    }

    fn line(&self) -> String {
        format!("{} (vendor {:#06x}, {:?}, {:?}, driver {:?}, surface {})", self.name, self.vendor, self.effective_kind(), self.api, self.driver, if self.surface_ok { "ok" } else { "rejected" })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pref {
    Auto,
    /// Case-insensitive substring of the adapter name.
    Name(String),
    /// Index in the enumerated list, as printed by `listing`.
    Index(usize),
}

impl Pref {
    pub fn parse(s: &str) -> Self {
        let t = s.trim();
        if t.is_empty() || t.eq_ignore_ascii_case("auto") {
            Self::Auto
        } else if let Ok(i) = t.parse() {
            Self::Index(i)
        } else {
            Self::Name(t.to_string())
        }
    }

    /// Command-line flag wins over the `SS_ADAPTER` environment variable.
    pub fn from_sources(flag: Option<&str>, env: Option<&str>) -> Self {
        flag.or(env).map_or(Self::Auto, Self::parse)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelectError {
    Empty,
    NoneCompatible,
}

#[derive(Clone, Debug)]
pub struct Choice {
    pub index: usize,
    pub log: String,
}

pub fn listing(a: &[AdapterDesc]) -> Vec<String> {
    a.iter().enumerate().map(|(i, d)| format!("[{i}] {}", d.line())).collect()
}

fn best(a: &[AdapterDesc], mut ok: impl FnMut(usize, &AdapterDesc) -> bool) -> Option<usize> {
    (0..a.len()).filter(|&i| ok(i, &a[i])).min_by_key(|&i| (a[i].rank(), i))
}

pub fn select(a: &[AdapterDesc], pref: &Pref) -> Result<Choice, SelectError> {
    if a.is_empty() {
        return Err(SelectError::Empty);
    }
    let mut why = String::new();
    let forced = match pref {
        Pref::Auto => None,
        Pref::Index(i) if *i >= a.len() => {
            let _ = write!(why, "override index {i} out of range, ");
            None
        }
        Pref::Index(i) if !a[*i].surface_ok => {
            let _ = write!(why, "override [{i}] cannot present to the surface, ");
            None
        }
        Pref::Index(i) => Some(*i),
        Pref::Name(n) => {
            let n = n.to_ascii_lowercase();
            let found = best(a, |_, d| d.surface_ok && d.name.to_ascii_lowercase().contains(&n));
            if found.is_none() {
                let _ = write!(why, "override {n:?} matches no surface-compatible adapter, ");
            }
            found
        }
    };
    if let Some(index) = forced {
        return Ok(Choice { index, log: format!("adapter [{index}] {}: selected by override {pref:?}", a[index].line()) });
    }
    let top = best(a, |_, _| true).ok_or(SelectError::Empty)?;
    let index = best(a, |_, d| d.surface_ok).ok_or(SelectError::NoneCompatible)?;
    if index != top {
        let _ = write!(why, "[{top}] {} cannot present to the surface, falling back, ", a[top].name);
    }
    let sel = &a[index];
    let integrated = a.iter().find(|d| d.effective_kind() == Kind::Integrated && d.name != sel.name);
    let basis = match (sel.effective_kind(), integrated) {
        (Kind::Discrete, Some(i)) => format!("hybrid system, discrete GPU preferred over integrated {}", i.name),
        (Kind::Discrete, None) => "discrete GPU preferred".to_string(),
        (Kind::Integrated, _) => "best available is an integrated GPU".to_string(),
        (k, _) => format!("best available is {k:?}"),
    };
    Ok(Choice { index, log: format!("adapter [{index}] {}: {why}{basis}", sel.line()) })
}
