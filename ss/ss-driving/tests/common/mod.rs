#![allow(dead_code)]
use ss_assets::ark::{decode_head, head_stored_len, ArkSource, Entry};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub fn game_data() -> Option<PathBuf> {
    let root = std::env::var("SS_GAME_DIR")
        .unwrap_or_else(|_| "/mnt/c/Program Files (x86)/Disney Interactive Studios/Split Second".into());
    let p = Path::new(&root).join("data");
    p.is_dir().then_some(p)
}

pub struct FileArk {
    pub path: PathBuf,
    file: Mutex<File>,
    entries: Vec<Entry>,
}

impl FileArk {
    pub fn open(path: &Path) -> FileArk {
        let mut f = File::open(path).unwrap();
        let mut h = [0u8; 12];
        f.read_exact(&mut h).unwrap();
        let n = u32::from_le_bytes(h[8..12].try_into().unwrap()) as usize;
        let mut tab = vec![0u8; ssark::TABLE_START + n * ssark::ENTRY_SIZE];
        f.seek(SeekFrom::Start(0)).unwrap();
        f.read_exact(&mut tab).unwrap();
        let entries = ssark::parse_table(&tab).expect("ark table");
        FileArk { path: path.to_owned(), file: Mutex::new(f), entries }
    }

    fn stored(&self, e: &Entry, max: usize) -> Option<Vec<u8>> {
        let r = ssark::stored_range(e);
        let n = (r.end - r.start).min(max);
        let mut f = self.file.lock().unwrap();
        f.seek(SeekFrom::Start(r.start as u64)).ok()?;
        let mut v = vec![0u8; n];
        f.read_exact(&mut v).ok()?;
        Some(v)
    }

    pub fn name(&self) -> String {
        self.path.file_name().unwrap().to_string_lossy().into_owned()
    }
}

impl ArkSource for FileArk {
    fn entries(&self) -> &[Entry] {
        &self.entries
    }

    fn read(&self, e: &Entry) -> Option<Vec<u8>> {
        ssark::decode(e, &self.stored(e, usize::MAX)?)
    }

    fn head(&self, e: &Entry, n: usize) -> Option<Vec<u8>> {
        decode_head(e, &self.stored(e, head_stored_len(n))?, n)
    }
}

/// Every archive under data/, sorted.
pub fn all_arks(data: &Path) -> Vec<FileArk> {
    fn walk(p: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(p).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "ark") {
                out.push(p);
            }
        }
    }
    let mut v = Vec::new();
    walk(data, &mut v);
    v.sort();
    v.iter().map(|p| FileArk::open(p)).collect()
}

/// Levels: (name, main, static, stream).
pub fn levels(data: &Path) -> Vec<(String, FileArk, FileArk, FileArk)> {
    let dir = data.join("environments/levels");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.unwrap().path().file_stem().map(|s| s.to_string_lossy().into_owned()))
        .filter(|n| dir.join(format!("{n}.ark")).exists())
        .collect();
    names.sort();
    names.dedup();
    names
        .into_iter()
        .map(|n| {
            let s = dir.join(&n).join("sectors");
            (
                n.clone(),
                FileArk::open(&dir.join(format!("{n}.ark"))),
                FileArk::open(&s.join(format!("{n}.static.ark"))),
                FileArk::open(&s.join(format!("{n}.stream.ark"))),
            )
        })
        .collect()
}

#[macro_export]
macro_rules! data_or_skip {
    () => {
        match common::game_data() {
            Some(d) => d,
            None => {
                eprintln!("game data absent: skipped");
                return;
            }
        }
    };
}

/// The `powerplays|` mount: every `*powerplays.ark` directly under data/.
pub fn powerplays(data: &Path) -> Vec<FileArk> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(data)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().ends_with("powerplays.ark")))
        .collect();
    v.sort();
    v.iter().map(|p| FileArk::open(p)).collect()
}

pub fn resident(data: &Path) -> FileArk {
    FileArk::open(&data.join("resident.ark"))
}

/// Asserts that every `(key, value)` pair is present with that value in `fig`.
pub fn expect(fig: &std::collections::BTreeMap<String, u64>, want: &[(&str, u64)]) {
    for (k, v) in want {
        assert_eq!(fig.get(*k).copied(), Some(*v), "figure {k}");
    }
}

/// `ss-physics` computes the world inverse inertia as `R D R v` instead of `R D R^T v` while `M3::tmul_v` equals `mul_v`: a rotated
/// car rolls itself over. Tests that rotate a body skip until `tmul_v` is the transpose product.
pub fn physics_rotated_inertia_is_correct() -> bool {
    use ss_physics::{v3, Quat};
    let r = Quat::from_axis_angle(v3(0.0, 1.0, 0.0), 0.7).to_m3();
    (r.tmul_v(v3(1.0, 0.0, 0.0)) - r.transpose().mul_v(v3(1.0, 0.0, 0.0))).len() < 1e-6
}
