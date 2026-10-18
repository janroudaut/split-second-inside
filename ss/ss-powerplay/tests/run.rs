mod common;
use ss_assets::ark::ArkSource;
use ss_level::description::LevelArchives;
use ss_powerplay::library::Library;
use ss_powerplay::runner::{Event, Runner};

#[test]
fn girder_drop() {
    let data = data_or_skip!();
    let pp = common::powerplays(&data);
    let res = common::resident(&data);
    for (name, main, _st, stream) in common::levels(&data).iter().filter(|l| l.0 == "downtown") {
        let a = LevelArchives { name, main, stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
        let lib = std::sync::Arc::new(Library::build(&a, 'b').unwrap());
        println!("defs {} timelines {} missing {:?} systems {}", lib.defs.len(), lib.timelines.len(), lib.missing, lib.pack.systems.len());
        let def = lib.defs.iter().position(|d| d.name.to_lowercase().contains("girder")).expect("girder");
        println!("def {} {:?} timelines {:?}", lib.defs[def].name, lib.defs[def].nice_name, lib.defs[def].timelines.iter().map(|t| &t.name).collect::<Vec<_>>());
        let mut r = Runner::new(lib.clone());
        r.start(def, &[]);
        let mut kinds = std::collections::BTreeMap::<i32, usize>::new();
        for t in 0..60 * 14 {
            let (ev, pieces) = r.tick();
            for e in &ev { if let Event::Start { kind, .. } = e { *kinds.entry(*kind).or_default() += 1; } }
            if t % 120 == 0 { println!("t={:.2}s events {} pieces {} visible {} animated {}", r.now(), ev.len(), pieces.len(), pieces.iter().filter(|p| p.visible).count(), pieces.iter().filter(|p| !p.palette.is_empty()).count()); }
        }
        println!("starts by kind {kinds:?}");
    }
}

#[test]
fn trigger_fires_girder() {
    use ss_powerplay::trigger::{Triggers, Vehicle};
    let data = data_or_skip!();
    let pp = common::powerplays(&data);
    let res = common::resident(&data);
    for (name, main, _st, stream) in common::levels(&data).iter().filter(|l| l.0 == "downtown") {
        let a = LevelArchives { name, main, stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
        let lib = std::sync::Arc::new(Library::build(&a, 'b').unwrap());
        let mut trg = Triggers::new(&lib);
        println!("triggers {} phantoms {}", lib.triggers.len(), trg.phantoms.len());
        let mut near = 0;
        for ph in &trg.phantoms { let t = &lib.triggers[ph.trigger]; let d: f32 = (0..3).map(|i| (t.position[i] - ph.center[i]).powi(2)).sum::<f32>().sqrt(); near += (d < t.radius.max(1.0) * 2.0) as usize; }
        println!("phantom centre within 2 radii of the XML sphere: {near}");
        let ph = trg.phantoms.iter().find(|p| lib.defs.iter().any(|d| d.name.contains("girder") && Some(d.id_crc) == Some(lib.triggers[p.trigger].powerplay_id_crc))).expect("girder phantom").clone();
        let mut r = Runner::new(lib.clone());
        let v = Vehicle { position: ph.center, forward: [0.0, 0.0, 1.0], speed: 0.0, player: true, last_lap: false, power: 3, button: true };
        let f = trg.evaluate(&lib, &mut r, &v);
        println!("fired {f:?} trigger {:?}", lib.triggers[ph.trigger]);
        let mut c = std::collections::BTreeMap::<(bool,bool,bool,bool,bool,String),usize>::new(); for t in &lib.triggers { *c.entry((t.enabled,t.auto_trigger,t.enable_for_owning_player,t.enable_for_opponents,t.dont_set_owner,t.kind.clone())).or_default() += 1; } println!("flag combos (enabled, auto, owning, opponents, dontSetOwner, type) {c:?}");
        assert!(!f.is_empty());
    }
}

#[test]
fn effects_drive_world() {
    use ss_physics::{v3, BodyDesc, Shape, Tf, World};
    use ss_powerplay::effects::Powerplays;
    use ss_powerplay::trigger::Vehicle;
    let data = data_or_skip!();
    let pp = common::powerplays(&data);
    let res = common::resident(&data);
    for (name, main, _st, stream) in common::levels(&data).iter().filter(|l| l.0 == "downtown") {
        let a = LevelArchives { name, main, stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
        let lib = std::sync::Arc::new(Library::build(&a, 'b').unwrap());
        let mut sys = Powerplays::new(lib.clone());
        let ph = sys.triggers.phantoms.iter().find(|p| lib.defs.iter().any(|d| d.name.contains("girder") && d.id_crc == lib.triggers[p.trigger].powerplay_id_crc)).unwrap().clone();
        let mut world = World::shipped();
        let probe = world.add_body(BodyDesc::dynamic(Shape::cuboid(0.5, 0.5, 0.5), Tf::at(v3(ph.center[0], ph.center[1] + 3.0, ph.center[2])), 100.0));
        let before = world.body_ids().count();
        let car = Vehicle { position: ph.center, forward: [0.0, 0.0, 1.0], speed: 0.0, player: true, last_lap: false, power: 3, button: true };
        let mut linked_moved = 0;
        for t in 0..600 {
            let v: &[Vehicle] = if t == 0 { std::slice::from_ref(&car) } else { &[] };
            sys.step(&mut world, v, &[probe]);
            world.step();
        }
        let after = world.body_ids().count();
        for id in world.body_ids() { if id != probe { let b = world.body(id); linked_moved += (b.lin_vel.len() > 0.0 || b.tf.pos.len() > 0.0) as usize; } }
        println!("bodies before {before} after {after}, probe at {:?}, linked bodies {linked_moved}", world.body(probe).tf.pos);
        assert!(after > before);
    }
}

#[test]
fn placement_near_trigger() {
    use ss_powerplay::runner::Runner;
    let data = data_or_skip!();
    let pp = common::powerplays(&data);
    let res = common::resident(&data);
    for (name, main, _st, stream) in common::levels(&data).iter().filter(|l| l.0 == "downtown") {
        let a = LevelArchives { name, main, stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
        let lib = std::sync::Arc::new(Library::build(&a, 'b').unwrap());
        let def = lib.defs.iter().position(|d| d.name.contains("girder")).unwrap();
        let trig = lib.triggers.iter().find(|t| t.powerplay_id_crc == lib.defs[def].id_crc).unwrap();
        println!("trigger at {:?} def world {:?}", trig.position, lib.defs[def].world);
        let mut r = Runner::new(lib.clone());
        r.start(def, &[]);
        let (_, pieces) = r.tick();
        for p in &pieces { println!("piece {} placement t {:?} system {:?}", p.model, p.placement.t, p.system); }
    }
}

#[test]
fn script_events() {
    use ss_powerplay::runner::Runner;
    let data = data_or_skip!();
    let pp = common::powerplays(&data);
    let res = common::resident(&data);
    for (name, main, _st, stream) in common::levels(&data).iter().filter(|l| l.0 == "downtown") {
        let a = LevelArchives { name, main, stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
        let lib = std::sync::Arc::new(Library::build(&a, 'b').unwrap());
        for key in ["girder", "road_explode", "skyscraper", "collapsing_building"] {
            let Some(def) = lib.defs.iter().position(|d| d.name.to_lowercase().contains(key)) else { continue };
            let mut r = Runner::new(lib.clone());
            r.start(def, &[]);
            for _ in 0..60 * 30 { let (ev, _) = r.tick(); for e in ev { if let Event::Script { name, params, .. } = e { println!("{key} t={:.2} {name} {params:?}", r.now()); } } }
        }
    }
}

#[test]
fn list_defs() {
    let data = data_or_skip!();
    let pp = common::powerplays(&data);
    let res = common::resident(&data);
    for (name, main, _st, stream) in common::levels(&data).iter().filter(|l| l.0 == "downtown") {
        let a = LevelArchives { name, main, stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
        for sub in ['a', 'b', 'c'] {
            let lib = Library::build(&a, sub).unwrap();
            for d in &lib.defs { if d.timelines.len() > 0 && d.name.contains("Powerplays\\Powerplays\\P") { println!("{sub} {} L{} world {:?} timelines {}", d.name.rsplit('\\').next().unwrap(), d.power_level, d.world[3], d.timelines.len()); } }
        }
    }
}
