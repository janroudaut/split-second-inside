//! H36: a rail contact of the car is judged by the chassis collision callback (docs/19 section 9). Skipped without the game folder.
mod common;
use ss_assets::ark::ArkSource;
use ss_sandbox::race::Phase;
use ss_sandbox::replay::Script;
use ss_sandbox::{Archives, Options, Sim};

const NORMAL: u32 = 0x1d;

fn with<R>(f: impl FnOnce(&Archives) -> R) -> Option<R> {
    let data = common::game_data()?;
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == "airport_test_03")?;
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    Some(f(&a))
}

struct Hit {
    before_mph: f32,
    tick_mph: f32,
    after_mph: f32,
    wrecked: bool,
}

/// Drives full throttle, steers right for one second at `steer_at` (seconds from the start of the script), and reads the first contact: the speed in the
/// tick before it (the first tick that loses more than 1 mph is the contact), in its tick, 15 ticks later, and whether the crash machine left normal driving.
fn run(a: &Archives, race: bool, script: &str) -> Hit {
    let o = Options { level: "airport_test_03".into(), subtrack: 'a', car: "truck_03".into(), slot: 8, race, wrecks: race, ..Options::default() };
    let mut sim = Sim::new(a, &o).unwrap();
    let s = Script::parse(script).unwrap();
    let mut go = None;
    let (mut prev, mut hit_at, mut before, mut at_hit) = (0.0f32, None, 0.0, 0.0);
    let (mut after, mut wrecked) = (0.0, false);
    for t in 0..2400u32 {
        if go.is_none() && sim.race.as_ref().is_none_or(|r| r.phase == Phase::Racing) {
            go = Some(t);
        }
        let tick = sim.tick(&s.at(go.map_or(0, |g| u64::from(t - g))));
        let mph = tick.report.speed_mph;
        if hit_at.is_none() && go.is_some() && prev - mph > 1.0 {
            (hit_at, before, at_hit) = (Some(t), prev, mph);
        }
        if let Some(h) = hit_at {
            wrecked |= sim.car.sim.f.state != NORMAL;
            if t == h + 15 {
                after = mph;
                break;
            }
        }
        prev = mph;
    }
    assert!(hit_at.is_some(), "no rail contact");
    Hit { before_mph: before, tick_mph: at_hit, after_mph: after, wrecked }
}

#[test]
fn a_shallow_rail_hit_keeps_the_speed_the_original_scrapes() {
    // the D4 keys of docs/38 W35: throttle from 2.5 s, a one-second right hold at about 36 mph
    let Some(h) = with(|a| run(a, false, "0:0,0,0;2.5:0,1,0;6.0:1,1,0;7.0:0,1,0")) else { return };
    eprintln!("FIG h36.d4 before={:.1} tick={:.1} after15={:.1} wrecked={}", h.before_mph, h.tick_mph, h.after_mph, h.wrecked);
    assert!(h.tick_mph / h.before_mph > 0.7, "contact tick ratio {}", h.tick_mph / h.before_mph);
    assert!(h.after_mph / h.before_mph > 0.7, "ratio 15 ticks later {}", h.after_mph / h.before_mph);
    assert!(!h.wrecked);
}

#[test]
fn a_hit_at_55_mph_wrecks_and_one_at_50_does_not() {
    let Some((soft, hard)) = with(|a| (run(a, true, "0:0,1,0;5.0:1,1,0;6.0:0,1,0"), run(a, true, "0:0,1,0;5.6:1,1,0;6.6:0,1,0"))) else { return };
    eprintln!("FIG h36.wreck soft={:.1}->{:.1} wrecked={} hard={:.1}->{:.1} wrecked={}", soft.before_mph, soft.after_mph, soft.wrecked, hard.before_mph, hard.after_mph, hard.wrecked);
    assert!(!soft.wrecked && soft.before_mph > 48.0 && soft.before_mph < 54.0);
    assert!(hard.wrecked && hard.before_mph > 54.0);
}
