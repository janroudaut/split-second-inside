mod common;
use ss_assets::ark::ArkSource;
use ss_level::description::{LevelArchives, LevelDescription};
use ss_level::names::LevelFile;
use ss_powerplay::anim;

#[test]
fn bindings() {
    let data = data_or_skip!();
    let pp = common::powerplays(&data);
    let res = common::resident(&data);
    for (name, main, _st, stream) in common::levels(&data).iter().filter(|l| l.0 == "downtown") {
        let a = LevelArchives { name, main, stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
        let d = LevelDescription::build(&a);
        for st in &d.subtracks {
            let Some(b) = a.file(&LevelFile::PowerplayBodies(st.letter)) else { continue };
            let pack = anim::read(&b).unwrap();
            let (mut n5, mut hit, mut dup) = (0, 0, 0);
            for (_, tl) in &st.timelines {
                for e in tl.effects.iter().filter(|e| e.kind == 5) {
                    n5 += 1;
                    let key = ss_level::names::model_path(&e.name).trim_end_matches(".model").to_ascii_lowercase();
                    let m = pack.systems.iter().filter(|s| s.key() == key).count();
                    hit += (m > 0) as usize;
                    dup += (m > 1) as usize;
                }
            }
            println!("FIG bindings.{}.type5={n5} bound={hit} duplicated={dup}", st.letter);
            assert!(hit * 10 >= n5 * 6, "{name} {}: only {hit} of {n5} type-5 entries find an animated system", st.letter);
        }
    }
}





#[test]
fn stretch_semantics() {
    let data = data_or_skip!();
    let pp = common::powerplays(&data);
    let res = common::resident(&data);
    let (mut n5, mut ok5, mut n4, mut ok4) = (0, 0, 0, 0);
    for (name, main, _st, stream) in common::levels(&data).iter().filter(|l| l.0 == "downtown") {
        let a = LevelArchives { name, main, stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
        let d = LevelDescription::build(&a);
        for st in &d.subtracks {
            let pack = anim::read(&a.file(&LevelFile::PowerplayBodies(st.letter)).unwrap()).unwrap();
            for (_, tl) in &st.timelines {
                for e in &tl.effects {
                    if e.end < e.start { continue }
                    if e.kind == 5 {
                        let key = ss_level::names::model_path(&e.name).trim_end_matches(".model").to_ascii_lowercase();
                        let Some(s) = pack.systems.iter().find(|s| s.key() == key && !s.clips.is_empty()) else { continue };
                        let dur = s.clips[0].raw.duration;
                        n5 += 1;
                        let r = (e.end - e.start) / dur;
                        if (r - e.stretch).abs() < 0.02 * e.stretch.max(1.0) { ok5 += 1 }
                    } else if e.kind == 4 {
                        let path = ss_level::names::normalize(&e.name);
                        let path = if path.ends_with(".xml") { path } else { format!("{path}.xml") };
                        let Some(b) = a.by_path(ss_level::names::Mount::Powerplays, &path) else { continue };
                        let Ok(t) = ss_level::powerplay::parse_timeline(&b) else { continue };
                        n4 += 1;
                        let r = (e.end - e.start) / t.total_time;
                        if (r - e.stretch).abs() < 0.02 * e.stretch.max(1.0) { ok4 += 1 }
                    }
                }
            }
        }
    }
    println!("FIG stretch.type5={n5} stretch.type5_window_is_duration_x_stretch={ok5} stretch.type4={n4} stretch.type4_window_is_total_x_stretch={ok4}");
    assert!((n5, ok5) == (221, 206));
}


#[test]
fn area_links() {
    let data = data_or_skip!();
    let pp = common::powerplays(&data);
    let res = common::resident(&data);
    for (name, main, _st, stream) in common::levels(&data).iter().filter(|l| l.0 == "downtown") {
        let a = LevelArchives { name, main, stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
        let d = LevelDescription::build(&a);
        for st in &d.subtracks {
            let parts = st.powerplay_parts.as_ref().unwrap();
            let (mut n9, mut hit) = (0, 0);
            let ids: std::collections::HashSet<String> = parts.areas.iter().filter_map(|x| x.event_name.split(',').nth(2).map(|s| s.to_owned())).collect();
            for (_, tl) in &st.timelines { for e in tl.effects.iter().filter(|e| e.kind == 9) { n9 += 1; hit += ids.contains(&e.event_id_string) as usize; } }
            println!("FIG area_links.{}.type9={n9} linked={hit}", st.letter);
            assert_eq!(n9, hit);
        }
    }
}


#[test]
fn car_shaders_do_not_use_skinning_constants() {
    let data = data_or_skip!();
    let res = common::resident(&data);
    let lib = ss_materials::Library::from_ark(&res);
    let h = ss_level::names::hash("vehicles/bodies/musclecar_12/musclecar_12_high.model");
    let d = ss_level::description::fetch(&res as &dyn ArkSource, h).unwrap();
    let m = ss_assets::model::Model::parse(&d).unwrap();
    let mm = ss_materials::materials::model_materials(&m, &[&lib], 1);
    let mut n = 0;
    for e in &mm.entries {
        if let Ok(mat) = &e.material {
            n += 1;
            let code = mat.shader.vs_code();
            assert!(!code.windows(32).any(|w| w == b"vertexTextureSkinning_packedData"), "car vertex shader reads the skinning constant");
        }
    }
    println!("car materials checked {n}");
    assert!(n > 0);
}
