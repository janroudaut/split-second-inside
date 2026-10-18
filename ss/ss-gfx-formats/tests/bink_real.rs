//! The shipped `data/movies` (94 `.bik` files, skipped when the install is absent): container figures and the decoder on a small card video.
use ss_gfx_formats::bink::Bink;
use ss_gfx_formats::bink_video::Decoder;
use std::io::Read;
use std::path::{Path, PathBuf};

fn movies() -> Option<PathBuf> {
    let root = std::env::var("SS_GAME_DIR").unwrap_or_else(|_| "/mnt/c/Program Files (x86)/Disney Interactive Studios/Split Second".into());
    let p = Path::new(&root).join("data/movies");
    p.is_dir().then_some(p)
}

fn all(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut v: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    v.sort();
    for p in v {
        if p.is_dir() {
            all(&p, out);
        } else if p.extension().is_some_and(|e| e == "bik") {
            out.push(p);
        }
    }
}

fn fnv(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf2_9ce4_8422_2325, |h, &x| (h ^ u64::from(x)).wrapping_mul(0x100_0000_01b3))
}

#[test]
fn the_94_shipped_videos_share_one_container_variant() {
    let Some(dir) = movies() else { return };
    let mut files = Vec::new();
    all(&dir, &mut files);
    assert_eq!(files.len(), 94);
    let (mut frames, mut bytes) = (0u64, 0u64);
    let mut sizes = std::collections::BTreeMap::new();
    let mut tracks = std::collections::BTreeMap::new();
    for f in &files {
        let mut d = vec![0u8; 1 << 15];
        let n = std::fs::File::open(f).unwrap().read(&mut d).unwrap();
        d.truncate(n);
        let len = std::fs::metadata(f).unwrap().len();
        let b = Bink::parse(&d).unwrap();
        let h = &b.header;
        assert_eq!((h.revision, h.video_flags), (b'i', 0), "{f:?}");
        assert!(b.is_key(0));
        assert_eq!(u64::from(u32::from_le_bytes(d[4..8].try_into().unwrap())) + 8, len, "{f:?}: file size field");
        frames += u64::from(h.frames);
        bytes += len;
        *sizes.entry((h.width, h.height)).or_insert(0) += 1;
        *tracks.entry(h.audio.len()).or_insert(0) += 1;
    }
    assert_eq!((frames, bytes), (57_446, 2_443_824_372));
    assert_eq!(sizes.into_iter().collect::<Vec<_>>(), [((256, 256), 19), ((320, 256), 15), ((640, 352), 27), ((640, 360), 1), ((1280, 720), 32)]);
    assert_eq!(tracks.into_iter().collect::<Vec<_>>(), [(0, 62), (2, 7), (5, 21), (6, 1), (7, 3)]);
}

#[test]
fn the_static_card_video_decodes_to_the_reference_frames() {
    let Some(dir) = movies() else { return };
    let d = std::fs::read(dir.join("screens/all/fe_mm_static.bik")).unwrap();
    let b = Bink::parse(&d).unwrap();
    assert_eq!((b.header.frames, b.header.width, b.header.height), (301, 256, 256));
    let mut dec = Decoder::new(&b.header).unwrap();
    for i in 0..b.header.frames as usize {
        let f = dec.decode(b.packets(i).unwrap().1).unwrap();
        let expect = match i {
            0 => Some(0x06e2_65ff_e18f_9caf),
            10 => Some(0x1aad_f628_c83d_e013),
            300 => Some(0xc156_91b3_4aa7_b4ab),
            _ => None,
        };
        if let Some(e) = expect {
            let mut all = f.y.clone();
            all.extend_from_slice(&f.u);
            all.extend_from_slice(&f.v);
            let hash = if i == 0 { fnv(&f.y) } else { fnv(&all) };
            assert_eq!(hash, e, "frame {i}");
        }
    }
}
