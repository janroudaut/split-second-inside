//! The victims of a powerplay candidate come from the estimator `0x448fe0` once the decision holds the AI track (docs/46 section 5.5): a car on the route
//! whose predicted path crosses a danger zone makes the trigger offered, a car off the route or no car does not.
mod common;
use ss_ai::lane::Position;
use ss_assets::ark::{find, ArkSource};
use ss_level::description::LevelArchives;
use ss_level::names::{hash, LevelFile};
use ss_powerplay::decision::danger_zones;
use ss_powerplay::effects::Powerplays;
use ss_powerplay::estimate::{self, Car};
use ss_powerplay::library::Library;
use ss_powerplay::trigger::Vehicle;
use std::sync::Arc;

#[test]
fn a_car_on_the_route_ahead_of_a_danger_zone_is_a_victim() {
    let data = data_or_skip!();
    let pp = common::powerplays(&data);
    let res = common::resident(&data);
    let (name, main, _st, stream) = common::levels(&data).into_iter().find(|l| l.0 == "downtown").unwrap();
    let a = LevelArchives { name: &name, main: &main, stream: &stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
    let lib = Arc::new(Library::build(&a, 'a').unwrap());
    let lip = ss_level::track::parse_lip(&main.read(find(main.entries(), hash(&LevelFile::TrackLip('a').path(&name))).unwrap()).unwrap()).unwrap();
    let lane = Arc::new(ss_sandbox::lane::lane_from_lip(&lip));
    let mut tried = 0;
    let mut proven = 0;
    let probe = Powerplays::new(lib.clone());
    for ph in probe.triggers.phantoms.iter() {
        let t = &lib.triggers[ph.trigger];
        let Some(def) = lib.defs.iter().position(|d| d.id_crc == t.powerplay_id_crc) else { continue };
        let ids: Vec<u32> = t.timelines.iter().map(|x| x.id_crc).collect();
        let zones = danger_zones(&lib, def, &ids);
        if zones.is_empty() || !t.enabled || t.auto_trigger {
            continue;
        }
        tried += 1;
        let speed = 30.0;
        let victim = (0..lane.links.len()).find_map(|l| {
            let w = lane.world(&Position { link: l, lateral: 0.5, along: 0.5 });
            let link = lane.locate_point(w)?;
            estimate::estimate(&lane, &Car { pos: w, link, speed, target_speed: speed, margin: 0.0 }, &zones).map(|_| w)
        });
        let Some(w) = victim else { continue };
        let mut sys = Powerplays::new(lib.clone());
        sys.decider.lane = Some(lane.clone());
        let level = lib.defs[def].power_level;
        let car = |index: usize, at: [f32; 3], player: bool| Vehicle { index, position: at, player, power: 100.0, speed, ..Default::default() };
        let mut world = ss_physics::World::shipped();
        sys.step(&mut world, &[car(0, ph.center, true)], &[]);
        assert!(!sys.decider.offers.iter().any(|o| o.trigger == ph.trigger), "no victim: not offered (level {level})");
        sys.step(&mut world, &[car(0, ph.center, true), car(1, w, false)], &[]);
        assert!(sys.decider.offers.iter().any(|o| o.trigger == ph.trigger), "a car on the route in the path of a zone: offered");
        let off = [w[0] + 2000.0, w[1], w[2] + 2000.0];
        sys.step(&mut world, &[car(0, ph.center, true), car(1, off, false)], &[]);
        assert!(!sys.decider.offers.iter().any(|o| o.trigger == ph.trigger), "a car off the track is not a victim");
        proven += 1;
        if proven == 3 {
            break;
        }
    }
    println!("FIG powerplay_victims.triggers_with_zones_tried={tried} powerplay_victims.proven={proven}");
    assert!(proven > 0, "no downtown A trigger could be proven");
}
