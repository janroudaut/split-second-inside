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
    use ss_powerplay::effects::Powerplays;
    use ss_powerplay::trigger::Vehicle;
    let data = data_or_skip!();
    let pp = common::powerplays(&data);
    let res = common::resident(&data);
    for (name, main, _st, stream) in common::levels(&data).iter().filter(|l| l.0 == "downtown") {
        let a = LevelArchives { name, main, stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
        let lib = std::sync::Arc::new(Library::build(&a, 'b').unwrap());
        let mut sys = Powerplays::new(lib.clone());
        sys.decider.switches.always_triggerable = true;
        let ph = sys.triggers.phantoms.iter().find(|p| lib.defs.iter().any(|d| d.name.contains("girder") && d.id_crc == lib.triggers[p.trigger].powerplay_id_crc)).expect("girder phantom").clone();
        let level = lib.defs.iter().find(|d| d.id_crc == lib.triggers[ph.trigger].powerplay_id_crc).unwrap().power_level;
        let car = |at: [f32; 3], power: f32, l1: bool, l2: bool| Vehicle { index: 0, position: at, player: true, power, l1, l2, ..Default::default() };
        let far = [ph.center[0] + 900.0, ph.center[1], ph.center[2]];
        let mut world = ss_physics::World::shipped();
        let mut step = |sys: &mut Powerplays, v: Vehicle| sys.step(&mut world, &[v], &[]);
        for _ in 0..5 {
            assert!(step(&mut sys, car(far, 100.0, true, true)).fired.is_empty());
        }
        assert!(sys.decider.presence(0).is_empty());
        let (l1, l2) = (level == 1, level != 1);
        // In the volume with the button up: a candidate, offered, not fired.
        assert!(step(&mut sys, car(ph.center, 100.0, false, false)).fired.is_empty());
        assert!(sys.decider.presence(0).contains(&ph.trigger));
        assert!(sys.decider.offers.iter().any(|o| o.trigger == ph.trigger));
        // Not enough power: no offer, the button does nothing.
        let price = sys.decider.switches.cost(level);
        let poor = step(&mut sys, car(ph.center, price - 0.5, l1, l2));
        assert!(poor.fired.is_empty() && poor.spent == 0.0 && sys.decider.offers.is_empty());
        // The other level's button does nothing; the right one fires on that very tick and costs the level's price.
        assert!(step(&mut sys, car(ph.center, 100.0, level != 1, level == 1)).fired.is_empty());
        let right = step(&mut sys, car(ph.center, 100.0, l1, l2));
        assert!(right.fired.is_empty() && right.spent == price, "the request is made in this step (level {level})");
        assert_eq!(sys.runner.instances(), 0);
        // The exe starts it at the beginning of the next frame (0x543fd0 runs before the candidates).
        let next = step(&mut sys, car(ph.center, 100.0, l1, l2));
        assert_eq!((next.fired.len(), sys.runner.instances()), (1, 1));
        // A started trigger is not offered again while its timelines run.
        let again = step(&mut sys, car(ph.center, 100.0, l1, l2));
        assert!(again.fired.is_empty() && again.spent == 0.0 && sys.runner.instances() == 1);
        println!("girder trigger {} level {level}: fired, instances {}", ph.trigger, sys.runner.instances());
    }
}

#[test]
fn level_three_needs_the_second_button() {
    use ss_powerplay::effects::Powerplays;
    use ss_powerplay::trigger::Vehicle;
    let data = data_or_skip!();
    let pp = common::powerplays(&data);
    let res = common::resident(&data);
    for (name, main, _st, stream) in common::levels(&data).iter().filter(|l| l.0 == "downtown") {
        let a = LevelArchives { name, main, stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
        let lib = std::sync::Arc::new(Library::build(&a, 'b').unwrap());
        let mut sys = Powerplays::new(lib.clone());
        sys.decider.switches.always_triggerable = true;
        let ph = sys.triggers.phantoms.iter().find(|p| {
            let t = &lib.triggers[p.trigger];
            t.enabled && !t.auto_trigger && !t.timelines.is_empty() && lib.defs.iter().any(|d| d.id_crc == t.powerplay_id_crc && d.power_level == 3 && !d.route_changing)
        });
        let ph = ph.expect("a level 3 trigger with a phantom").clone();
        let car = |power: f32, l1: bool, l2: bool| Vehicle { index: 0, position: ph.center, player: true, power, l1, l2, ..Default::default() };
        let mut world = ss_physics::World::shipped();
        let mut step = |sys: &mut Powerplays, v: Vehicle| sys.step(&mut world, &[v], &[]);
        let at = |sys: &Powerplays| sys.runner.instances();
        step(&mut sys, car(100.0, false, false));
        assert!(sys.decider.offers.iter().any(|o| o.trigger == ph.trigger && o.level == 3));
        // The level 1 button alone does nothing, not even next step.
        for _ in 0..2 {
            assert_eq!((step(&mut sys, car(100.0, true, false)).spent, at(&sys)), (0.0, 0));
        }
        // 99 percent is not enough for level 3 (cost 100).
        step(&mut sys, car(99.0, false, true));
        assert!(sys.decider.offers.is_empty() && at(&sys) == 0);
        // The level 2/3 button requests it (cost 100) and the next step starts it.
        let r = step(&mut sys, car(100.0, false, true));
        assert_eq!((r.fired.len(), r.spent), (0, 100.0));
        let s = step(&mut sys, car(100.0, false, true));
        assert_eq!((s.fired.len(), at(&sys)), (1, 1));
    }
}

#[test]
fn overlay_switches_and_automatic_firing() {
    use ss_powerplay::effects::Powerplays;
    use ss_powerplay::trigger::Vehicle;
    let data = data_or_skip!();
    let pp = common::powerplays(&data);
    let res = common::resident(&data);
    for (name, main, _st, stream) in common::levels(&data).iter().filter(|l| l.0 == "downtown") {
        let a = LevelArchives { name, main, stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
        let lib = std::sync::Arc::new(Library::build(&a, 'b').unwrap());
        let run = |disabled: bool, auto: bool| {
            let mut sys = Powerplays::new(lib.clone());
            let ph = sys.triggers.phantoms.iter().find(|p| lib.defs.iter().any(|d| d.name.contains("girder") && d.id_crc == lib.triggers[p.trigger].powerplay_id_crc)).unwrap().clone();
            let crc = lib.triggers[ph.trigger].powerplay_id_crc;
            if disabled {
                sys.decider.disabled.insert(crc);
            }
            if auto {
                sys.decider.auto_triggered.insert(crc);
            }
            let mut world = ss_physics::World::shipped();
            let car = Vehicle { index: 0, position: ph.center, player: true, power: 0.0, l1: false, l2: false, ..Default::default() };
            let n: usize = (0..3).map(|_| sys.step(&mut world, &[car], &[]).fired.len()).sum();
            n
        };
        assert_eq!(run(false, false), 0, "no button, no power, no automatic flag");
        assert_eq!(run(false, true), 1, "Auto Triggered fires with no button and no power");
        assert_eq!(run(true, true), 0, "Enabled = false removes the candidate");
    }
}

#[test]
fn leaving_candidate_lasts_half_a_second() {
    use ss_powerplay::effects::Powerplays;
    use ss_powerplay::trigger::Vehicle;
    let data = data_or_skip!();
    let pp = common::powerplays(&data);
    let res = common::resident(&data);
    for (name, main, _st, stream) in common::levels(&data).iter().filter(|l| l.0 == "downtown") {
        let a = LevelArchives { name, main, stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
        let lib = std::sync::Arc::new(Library::build(&a, 'b').unwrap());
        let mut sys = Powerplays::new(lib);
        let ph = sys.triggers.phantoms[0].clone();
        let mut world = ss_physics::World::shipped();
        let car = |at: [f32; 3]| Vehicle { index: 0, position: at, player: true, power: 0.0, l1: false, l2: false, ..Default::default() };
        sys.step(&mut world, &[car(ph.center)], &[]);
        assert!(sys.decider.presence(0).contains(&ph.trigger));
        let far = [ph.center[0] + 900.0, ph.center[1], ph.center[2]];
        let mut gone = None;
        for t in 1..=60 {
            sys.step(&mut world, &[car(far)], &[]);
            if gone.is_none() && !sys.decider.presence(0).contains(&ph.trigger) {
                gone = Some(t);
            }
        }
        assert_eq!(gone, Some(30), "slot lasts 30 ticks after the car left");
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
        sys.decider.switches.always_triggerable = true;
        let car = Vehicle { index: 0, position: ph.center, player: true, power: 100.0, l1: true, l2: true, ..Default::default() };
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

