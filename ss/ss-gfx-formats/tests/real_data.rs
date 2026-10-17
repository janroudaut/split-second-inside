//! Tests on the 136 shipped movies (`out/resident/**/*.gfx`); they skip when the extraction is absent.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use ss_gfx_formats::*;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).canonicalize().unwrap()
}

fn movies() -> Vec<(PathBuf, GfxFile)> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "gfx") {
                out.push(p);
            }
        }
    }
    let mut paths = Vec::new();
    walk(&root().join("../../out/resident"), &mut paths);
    paths.sort();
    paths
        .into_iter()
        .map(|p| {
            let f = GfxFile::parse(&std::fs::read(&p).unwrap()).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            (p, f)
        })
        .collect()
}

#[test]
fn all_movies_parse_and_match_the_spec_counts() {
    let m = movies();
    if m.is_empty() {
        return;
    }
    assert_eq!(m.len(), 136);
    let mut rates: BTreeMap<u32, usize> = BTreeMap::new();
    let (mut shapes, mut edit, mut fonts, mut sprites, mut buttons, mut do_action, mut init) = (0, 0, 0, 0, 0, 0, 0);
    let (mut images, mut exports, mut imports) = (0, 0, 0);
    let mut nested_actions = 0;
    for (p, f) in &m {
        assert_eq!(f.version, 8, "{}", p.display());
        *rates.entry(f.frame_rate as u32).or_default() += 1;
        assert!(f.exporter_info().is_some_and(|e| e.version == 0x214));
        images += f.external_images().count();
        exports += f.exports().count();
        imports += f.imports().count();
        for t in &f.tags {
            match t {
                Tag::DoAction(_) => do_action += 1,
                Tag::DoInitAction { .. } => init += 1,
                _ => {}
            }
        }
        f.walk(&mut |t| match t {
            Tag::DefineShape(_) => shapes += 1,
            Tag::DefineEditText(_) => edit += 1,
            Tag::DefineFont3(_) => fonts += 1,
            Tag::DefineSprite(_) => sprites += 1,
            Tag::DefineButton2(_) => buttons += 1,
            Tag::DoAction(_) => nested_actions += 1,
            _ => {}
        });
    }
    assert_eq!(rates, BTreeMap::from([(12, 3), (30, 110), (60, 23)]));
    assert_eq!((do_action, init), (232, 26));
    assert_eq!(nested_actions, 232 + 2527);
    assert_eq!((images, exports, imports), (1466, 1556, 146));
    assert_eq!((shapes, edit, fonts, sprites, buttons), (996 + 338 + 49 + 104, 1241, 79, 2093, 1));
}

#[test]
fn action_coverage_over_all_movies() {
    let m = movies();
    if m.is_empty() {
        return;
    }
    let mut c = Coverage::default();
    for (_, f) in &m {
        c.add(f);
    }
    assert_eq!((c.blocks, c.actions), (2785, 44737));
    assert_eq!(c.opcodes.len(), 50);
    let op = |name: &str| (0..=255u8).find(|&x| mnemonic(x) == Some(name)).unwrap();
    assert_eq!(c.opcodes[&op("Push")], 15912);
    assert_eq!(c.opcodes[&op("GetMember")], 5989);
    assert_eq!(c.opcodes[&op("DefineFunction")], 493);
    assert_eq!(c.opcodes[&op("DefineFunction2")], 480);
    assert!(!c.opcodes.contains_key(&op("Try")) && !c.opcodes.contains_key(&op("With")));
    assert_eq!((c.constant_pools, c.largest_pool, c.pool_strings.len()), (198, 187, 2231));
    assert_eq!((c.function_names.len(), c.function_names.values().sum::<usize>(), c.anonymous_functions), (473, 714, 259));
    assert_eq!(c.push_kinds["constant"], 15857);
    assert_eq!(c.push_kinds["register"], 3683);
    assert!(!c.push_kinds.contains_key("float"));
    assert_eq!((c.fs_commands.len(), c.fs_commands.values().sum::<usize>(), c.fs_commands["PlaySound"]), (46, 390, 180));
    assert_eq!(c.play_sound_events.len(), 16);
    assert!(c.play_sound_events.contains("Menu/Menu/Unlock_car1"));
}

#[test]
fn bound_commands_exist_in_the_movies() {
    let m = movies();
    let tsv = root().join("../../specs/data/gfx_commands.tsv");
    let Ok(tsv) = std::fs::read_to_string(tsv) else { return };
    if m.is_empty() {
        return;
    }
    let mut c = Coverage::default();
    m.iter().for_each(|(_, f)| c.add(f));
    let strip = |n: &str| n.rsplit('.').next().unwrap().to_string();
    let names: BTreeSet<&str> = tsv.lines().filter(|l| !l.starts_with('#')).skip(1).filter_map(|l| l.split('\t').nth(1)).filter(|n| !n.is_empty()).collect();
    assert_eq!(names.len(), 261);
    let defined = names.iter().filter(|n| c.function_names.contains_key(&strip(n))).count();
    let seen = names.iter().map(|n| strip(n)).filter(|n| c.function_names.contains_key(n) || c.pool_strings.contains(n) || c.push_strings.contains(n)).count();
    assert_eq!((defined, seen), (252, 257));
}

#[test]
fn fonts_assets_and_text() {
    let m = movies();
    let Some((_, hud)) = m.iter().find(|(p, _)| p.ends_with("hud/hud.gfx")) else { return };
    let e = hud.exporter_info().unwrap();
    assert_eq!((e.version, e.movie_name.as_str(), e.prefix.as_str()), (0x214, "hud", ""));
    assert!(hud.imports().any(|(u, _, n)| u.ends_with("gfxfontlib.swf") && n == "$HudFontB"));
    let img = hud.external_images().next().unwrap();
    assert_eq!((img.name.as_str(), img.file_name.as_str(), img.width, img.height), ("HUD_WrongWay_NegativeBrackets", "HUD_WrongWay_NegativeBrackets.tga", 256, 256));
    let mut texts = Vec::new();
    hud.walk(&mut |t| {
        if let Tag::DefineEditText(e) = t {
            texts.push(e.clone());
        }
    });
    let first = &texts[0];
    assert!(first.is_html() && first.text.as_deref().unwrap().starts_with("<p align=\"center\"><font face=\"$HudFontB\""));
    assert_eq!((first.font_id, first.font_height), (Some(0x41), Some(3600)));
    let mut names = BTreeSet::new();
    for (_, f) in &m {
        for font in f.fonts() {
            assert_eq!(font.glyphs.len(), font.codes.len());
            assert!(font.layout.as_ref().is_none_or(|l| l.advances.len() == font.glyphs.len()));
            names.insert(font.name.clone());
        }
    }
    assert!(names.contains("Arial\0") || names.contains("Arial"));
}
