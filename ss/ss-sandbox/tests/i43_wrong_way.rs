//! Wrong way on the live sim (docs/43 section 10, docs/51 section 6.23): the time driven against the link (`cTrackLogic` `0x437920`), the warning at 2 s
//! (`cRespot` `+0xd`), the forced respot after 6 s (`0x439d80`) and the HUD element (`0x4c56b0`). Skipped without the game folder; no GPU.
//! `HUD_OUT=<dir>` writes the frames.
mod common;
use ss_assets::ark::ArkSource;
use ss_driving::car::{frame_from_forward_up, Controls};
use ss_frontend::screens::Language;
use ss_hud::feed::Labels;
use ss_physics::v3;
use ss_sandbox::hud::HudLayer;
use ss_sandbox::race::Phase;
use ss_sandbox::{Archives, Options, Sim};

fn with_sim<R>(f: impl FnOnce(&mut Sim, &dyn ArkSource) -> R) -> Option<R> {
    let data = common::game_data()?;
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == "downtown")?;
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let o = Options { level: "downtown".into(), subtrack: 'a', race: true, wrecks: true, ..Options::default() };
    let mut sim = Sim::new(&a, &o).unwrap();
    let go = Controls::default();
    while !sim.race.as_ref().is_some_and(|r| r.phase == Phase::Racing) {
        sim.tick(&go);
    }
    Some(f(&mut sim, &resident))
}

/// Turns the car round on the spot: same place, the forward axis reversed.
fn turn_round(sim: &mut Sim) {
    let w = sim.car.origin(&sim.level.world);
    let fwd = sim.level.world.body(sim.car.body).tf.rot.rotate(v3(0.0, 0.0, 1.0));
    sim.car.respawn(&mut sim.level.world, w, frame_from_forward_up(fwd * -1.0, v3(0.0, 1.0, 0.0)));
}

fn shot(layer: &HudLayer, name: &str) {
    if let Ok(dir) = std::env::var("HUD_OUT") {
        let mut px = [24u8, 28, 36, 255].repeat(1280 * 720);
        layer.canvas((1280, 720)).resolve_onto(&mut px);
        std::fs::write(format!("{dir}/{name}.png"), ss_hud::png::encode(1280, 720, &px)).unwrap();
    }
}

fn lit(layer: &HudLayer) -> usize {
    let mut px = [0u8, 0, 0, 255].repeat(1280 * 720);
    layer.canvas((1280, 720)).resolve_onto(&mut px);
    px.chunks(4).filter(|p| p[0] > 8 || p[1] > 8 || p[2] > 8).count()
}

#[test]
fn a_car_driving_forward_down_the_lane_never_accumulates_wrong_way() {
    let Some(max) = with_sim(|sim, _| {
        let go = Controls { throttle: 1.0, ..Controls::default() };
        let mut max = 0.0f32;
        for _ in 0..60 * 12 {
            sim.tick(&go);
            max = max.max(sim.wrecks.as_ref().unwrap().wrong_way.seconds);
        }
        max
    }) else {
        return eprintln!("game data absent: skipped");
    };
    println!("FIG i43.forward_max_s={max:.2}");
    assert!(max < 0.5, "{max}");
}

#[test]
fn a_car_facing_the_wrong_way_gets_the_warning_at_two_seconds_and_the_forced_respot_after_six() {
    let Some(()) = with_sim(|sim, resident| {
        let mut layer = HudLayer::headless(resident, Labels::english(), None, Language::English).expect("hud assets");
        turn_round(sim);
        let go = Controls { throttle: 1.0, ..Controls::default() };
        let (mut warn_t, mut respot_t, mut back_t) = (None, None, None);
        let (mut before, mut after) = (0, 0);
        for t in 1..60 * 20u32 {
            sim.tick(&go);
            layer.update_sim(sim, 1.0 / 60.0);
            let w = sim.wrecks.as_ref().unwrap();
            let secs = w.wrong_way.seconds;
            if warn_t.is_none() && sim.wrong_way().is_some_and(|s| s.0) {
                warn_t = Some((t, secs));
                before = lit(&layer);
                for _ in 0..40 {
                    layer.update_sim(sim, 1.0 / 30.0);
                }
                after = lit(&layer);
                shot(&layer, "wrong_way_warning");
            }
            if respot_t.is_none() && w.wreck.rider.state != ss_modes::wreck::rider::ON_TRACK {
                respot_t = Some((t, secs));
            }
            if respot_t.is_some() && w.respots == 1 && back_t.is_none() {
                back_t = Some((t, secs));
            }
            if back_t.is_some_and(|b| t > b.0 + 180) {
                break;
            }
        }
        for _ in 0..60 {
            layer.update_sim(sim, 1.0 / 30.0);
        }
        let cleared = lit(&layer);
        shot(&layer, "wrong_way_cleared");
        let (warn, respot, back) = (warn_t.expect("warning"), respot_t.expect("respot started"), back_t.expect("car put back"));
        println!("FIG i43.warning_tick={} at_s={:.2} respot_tick={} at_s={:.2} back_tick={} lit_before={before} lit_after={after} lit_cleared={cleared}", warn.0, warn.1, respot.0, respot.1, back.0);
        assert!((warn.1 - 2.0).abs() < 0.05, "warning at {}", warn.1);
        assert!(respot.1 > 6.0 && respot.1 < 6.1, "respot at {}", respot.1);
        assert!(after > before + 1000, "the element draws: {before} -> {after}");
        assert!(cleared < before + 2000, "the element hid after the respot: {cleared}");
        let w = sim.wrecks.as_ref().unwrap();
        assert!(w.wrong_way.seconds < 1.0, "cleared by the respot: {}", w.wrong_way.seconds);
        assert!(!sim.wrong_way().unwrap().0);
    }) else {
        return eprintln!("game data absent: skipped");
    };
}

/// Reverse gear with the car facing along the lane: velocity dot forward below -0.1 is the second leg of the XOR.
#[test]
fn reversing_down_the_lane_counts_as_wrong_way_too() {
    let Some(secs) = with_sim(|sim, _| {
        let back = Controls { brake: 1.0, ..Controls::default() };
        let mut max = 0.0f32;
        for _ in 0..60 * 5 {
            sim.tick(&back);
            max = max.max(sim.wrecks.as_ref().unwrap().wrong_way.seconds);
        }
        let v = sim.level.world.body(sim.car.body);
        println!("FIG i43.reverse_max_s={max:.2} speed_along_fwd={:.2}", v.lin_vel.dot(v.tf.rot.rotate(v3(0.0, 0.0, 1.0))));
        max
    }) else {
        return eprintln!("game data absent: skipped");
    };
    assert!(secs > 1.0, "{secs}");
}

/// The movie functions the feeds call exist (`call` of the feed discards a miss): `ShowWrongWay`, `HideWrongWay`, `NemesisMultiplierClearPips`; the pips drain.
#[test]
fn the_movies_have_the_wrong_way_and_the_pip_reset_functions() {
    let data = data_or_skip!();
    let resident = common::resident(&data);
    let mut layer = HudLayer::headless(&resident, Labels::english(), Some("Nemesis"), Language::English).expect("hud assets");
    let race = ss_hud::feed::RaceHud { position: 8, racers: 8, lap: 1, laps: 1, ..Default::default() };
    let m = layer.movies_mut();
    assert!(m.set_wrong_way(true) && m.set_wrong_way(false));
    for _ in 0..40 {
        m.update(&race, 1.0 / 30.0);
    }
    let empty = lit(&layer);
    let m = layer.movies_mut();
    for n in 1..=3 {
        m.fill_pip(n);
    }
    for _ in 0..40 {
        m.update(&race, 1.0 / 30.0);
    }
    let full = lit(&layer);
    let m = layer.movies_mut();
    assert!(m.clear_pips(3));
    for _ in 0..240 {
        m.update(&race, 1.0 / 30.0);
    }
    let cleared = lit(&layer);
    println!("FIG i43.pips_lit_empty={empty} full={full} cleared={cleared}");
    assert!(full > empty + 500 && cleared < full - 300, "{empty} {full} {cleared}");
}
