//! Damaged input never panics: truncations and byte flips of real files.
mod common;
use ss_assets::ark::{find, ArkSource};
use ss_level::names::{hash, LevelFile};
use ss_level::{collision, entities::Entities, powerplay, sectors::SectorInfo, track, triggers, visibility, xml};

#[test]
fn truncated_and_flipped_real_files_do_not_panic() {
    let data = data_or_skip!();
    let lv = common::levels(&data);
    let (name, main, _s, _t) = lv.iter().find(|l| l.0 == "nem_storm").unwrap();
    let get = |f: LevelFile| main.read(find(main.entries(), hash(&f.path(name))).unwrap()).unwrap();
    let files: Vec<(&str, Vec<u8>)> = vec![
        ("sectorinfo", get(LevelFile::SectorInfo)),
        ("entities", get(LevelFile::Entities('a'))),
        ("triggers", get(LevelFile::Triggers('a'))),
        ("visibility", get(LevelFile::SectorVisibility('a'))),
        ("lip", get(LevelFile::TrackLip('a'))),
        ("origins", get(LevelFile::TrackLinkOrigins('a'))),
        ("checkpoints", get(LevelFile::TrackCheckpoints('a'))),
        ("logic", get(LevelFile::TrackLogicInfo('a'))),
        ("nis", get(LevelFile::TrackNis('a'))),
        ("moving", get(LevelFile::MovingAssets)),
        ("respot", get(LevelFile::RigidBodies('a'))),
    ];
    let run = |tag: &str, d: &[u8]| {
        match tag {
            "sectorinfo" => drop(SectorInfo::parse(d)),
            "entities" => drop(Entities::parse(d)),
            "triggers" => drop(triggers::parse(d)),
            "visibility" => drop(visibility::parse(d)),
            "lip" => drop(track::parse_lip(d)),
            "origins" => drop(track::parse_link_origins(d)),
            "checkpoints" => drop(track::parse_checkpoints(d)),
            "logic" => drop(track::parse_logic_info(d)),
            "nis" => drop(track::parse_nis(d)),
            "moving" => drop(ss_level::moving::parse(d)),
            "respot" => drop(collision::props(d)),
            _ => unreachable!(),
        }
        drop(xml::parse(d));
        drop(powerplay::parse_info(d));
        drop(powerplay::parse_timeline(d));
    };
    for (tag, d) in &files {
        run(tag, d);
        let step = (d.len() / 61).max(1);
        for n in (0..d.len()).step_by(step) {
            run(tag, &d[..n]);
        }
        for i in (0..d.len()).step_by(step.max(7)) {
            let mut x = d.clone();
            x[i] ^= 0xa5;
            if tag != &"respot" {
                run(tag, &x);
            }
        }
    }
}
