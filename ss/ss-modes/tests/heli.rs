//! The helicopter modes against the original bytes (`tools/modes/golden_b33.py`, `specs/data/modes-golden-*.tsv`) and the real parameter files.
use ss_modes::heli::*;
use ss_modes::timetrial::{ai_times, Curve};
use ss_modes::Setup;
use std::collections::HashMap;

type Map = HashMap<String, u32>;

fn rows(text: &str) -> Vec<(Map, Map)> {
    let kv = |s: &str| -> Map { s.split_whitespace().map(|t| t.split_once('=').map(|(k, v)| (k.to_string(), u32::from_str_radix(v, 16).unwrap())).unwrap()).collect() };
    text.lines().map(|l| l.strip_prefix("in ").unwrap().split_once(" => ").map(|(i, o)| (kv(i), kv(o))).unwrap()).collect()
}

fn f(m: &Map, k: &str) -> f32 {
    f32::from_bits(m[k])
}

#[test]
fn destroyed_score_matches_the_original() {
    let (mut kills, mut hits, mut running) = (0, 0, 0);
    for (n, (i, o)) in rows(include_str!("../../../specs/data/modes-golden-heliscore.tsv")).iter().enumerate() {
        let mut s = DestroyedScore {
            enabled: i["ien"] != 0,
            high: f(i, "fhigh"),
            low: f(i, "flow"),
            timer: f(i, "ftimer"),
            per_death: f(i, "fper"),
            damaged: f(i, "fdmg"),
            counted: i["icount"] as i32,
            t: f(i, "ft0"),
            active: i["iactive"] != 0,
            damaged_paid: i["iflag35"] != 0,
        };
        let r = s.update(f(i, "fdt"), i["itotal"] as i32, i["ihit"] != 0);
        let ev = match (r.begin, r.end) {
            (true, true) => 6,
            (true, false) => 1,
            (false, true) => 2,
            _ => 0,
        };
        assert_eq!(ev, o["oevents"], "row {n} events");
        assert_eq!(r.added.len() as u32, o["onscore"], "row {n} count");
        for (k, key) in ["fs0", "fs1"].iter().enumerate() {
            if let Some(v) = r.added.get(k) {
                assert_eq!(v.to_bits(), o[*key], "row {n} {key}");
            }
        }
        assert_eq!((s.counted as u32, s.t.to_bits(), u32::from(s.active), u32::from(s.damaged_paid)), (o["ocount"], o["ot"], o["oactive"], o["oflag35"]), "row {n} state");
        if i["ien"] != 0 {
            assert_eq!(r.running as u32, o["oint"], "row {n} running");
            running += (r.running != 0) as usize;
        }
        kills += (r.added.len() > 0 && r.end) as usize;
        hits += r.begin as usize;
    }
    assert!(kills > 50 && hits > 100 && running > 100, "{kills} {hits} {running}");
}

#[test]
fn damage_tail_matches_the_original() {
    let (mut destroyed, mut updated) = (0, 0);
    for (n, (i, o)) in rows(include_str!("../../../specs/data/modes-golden-helidamage.tsv")).iter().enumerate() {
        let mut d = Damage::new(DamageConfig { life: i["ilife"] as i32, level_one: 1, level_two: 4, health_shown: i["ishow"] != 0 });
        d.damage = i["idmg"] as i32;
        d.set_state(i["idone"] != 0, i["if35"] != 0);
        let r = d.frame();
        let calls = if d.damage >= d.cfg.life { u32::from(!(i["idone"] != 0)) } else { 2 };
        assert_eq!(o["ocalls"], calls, "row {n} calls");
        assert_eq!(r.just_destroyed, calls == 1, "row {n}");
        assert_eq!(r.health.to_bits(), o["fhealth"], "row {n} health");
        assert_eq!(r.stage as u32, o["ostage"], "row {n} stage");
        assert_eq!(o["omgr"], i["if35"], "row {n}: the golden hooks the destroy path, which is what sets the byte");
        assert_eq!(r.destroyed, i["if35"] != 0 || r.just_destroyed, "row {n} byte");
        destroyed += r.just_destroyed as usize;
        updated += (calls == 2) as usize;
    }
    assert!(destroyed > 50 && updated > 200, "{destroyed} {updated}");
}

#[test]
fn air_revenge_times_match_the_original() {
    for (n, (i, o)) in rows(include_str!("../../../specs/data/modes-golden-airrevenge.tsv")).iter().enumerate() {
        let k = i["isamples"] as usize;
        let c = Curve { samples: (0..k).map(|q| f(i, &format!("fc.{q}"))).collect(), abscissa_max: f(i, "fxmax"), ordinate_scale: f(i, "fscale") };
        let mut q = 0;
        let t = ai_times(f(i, "fttb"), c.eval(f(i, "fdcb") + f(i, "fmod")), f(i, "frand"), &mut || {
            q += 1;
            f(i, &format!("fr.{}", q - 1))
        });
        let want: [u32; 8] = std::array::from_fn(|q| o[&format!("fo.{q}")]);
        assert_eq!(t.map(f32::to_bits), want, "row {n}");
    }
}

#[test]
fn air_strike_scores_match_the_original() {
    for (n, (i, o)) in rows(include_str!("../../../specs/data/modes-golden-airstrike.tsv")).iter().enumerate() {
        let t = StrikeTable { scores: std::array::from_fn(|q| f(i, &format!("ft.{q}"))), randomness: f(i, "frand") };
        let mut q = 0;
        let got = t.generate(|| {
            q += 1;
            f(i, &format!("fr.{}", q - 1))
        });
        let want: [u32; 8] = std::array::from_fn(|q| o[&format!("fo.{q}")]);
        assert_eq!(got.map(f32::to_bits), want, "row {n}");
    }
}

#[test]
fn time_trial_times_match_the_original_and_use_the_cell_of_the_air_revenge_randomness() {
    for (n, (i, o)) in rows(include_str!("../../../specs/data/modes-golden-timetrial.tsv")).iter().enumerate() {
        let k = i["isamples"] as usize;
        let c = Curve { samples: (0..k).map(|q| f(i, &format!("fc.{q}"))).collect(), abscissa_max: f(i, "fxmax"), ordinate_scale: f(i, "fscale") };
        let mut q = 0;
        let t = ai_times(f(i, "fttb"), c.eval(f(i, "fdcb") + f(i, "fmod")), f(i, "frand"), &mut || {
            q += 1;
            f(i, &format!("fr.{}", q - 1))
        });
        let want: [u32; 8] = std::array::from_fn(|q| o[&format!("fo.{q}")]);
        assert_eq!(t.map(f32::to_bits), want, "row {n}");
    }
}

fn root_text(rel: &str) -> Option<String> {
    std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(rel)).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
}

fn mode_setup(game_mode: &str) -> Option<Setup> {
    let h = ss_modes::setup::file_of(game_mode).bytes().fold(0u32, |h, c| h.wrapping_mul(31).wrapping_add(u32::from(c)));
    root_text(&format!("out/resident/_unnamed/{h:08x}.txt")).map(|t| Setup::parse(&t))
}

#[test]
fn air_revenge_ends_the_frame_the_fourth_level_two_hit_lands() {
    let (Some(setup), Some(t)) = (mode_setup("HelicopterRevenge"), root_text("out/resident/gamelogic/nemesis/helicopterrevenge.params")) else { return };
    let mut s = Session::new(Mode::Revenge, &setup, &Setup::parse(&t));
    assert_eq!((s.damage.cfg.life, s.damage.cfg.level_two, s.damage.cfg.health_shown), (16, 4, true));
    let mut stages = Vec::new();
    for cycle in 0..4 {
        s.damage.powerplay_starts(2);
        for _ in 0..90 {
            s.update(&Frame::default());
        }
        let d = s.update(&Frame { hits: 3, ..Frame::default() });
        stages.push(d.stage);
        assert_eq!(s.over(), cycle == 3, "cycle {cycle}");
    }
    assert_eq!(stages, [0, 1, 2, 3], "the extra hits of a cycle add nothing");
    assert!(s.damage.destroyed() && (s.finished_at.unwrap() - 6.0).abs() < 0.1, "{:?}", s.finished_at);
    let times = [-1.0, 130.0, 150.0, 160.0, 170.0, 180.0, 190.0, 200.0];
    let f = s.finish(&times);
    assert_eq!((f.order[0], f.score, f.scores.len()), (0, -1, 0));
}

#[test]
fn air_strike_ends_two_seconds_after_the_third_wreck_and_scores_the_helicopter() {
    let (Some(setup), Some(t)) = (mode_setup("HelicopterSurvival"), root_text("out/resident/gamelogic/nemesis/helicoptersurvival.params")) else { return };
    let mut s = Session::new(Mode::Strike, &setup, &Setup::parse(&t));
    assert_eq!((s.lives.lives, s.score_cfg.high, s.score_cfg.low, s.score_cfg.damaged), (3, 5000.0, 5000.0, 1000.0));
    assert!(!s.damage.cfg.health_shown, "IsDestroyable is false");
    let wreck = |s: &mut Session| {
        for st in [ss_modes::survival::rider::CRASHING, ss_modes::survival::rider::ON_TRACK] {
            for _ in 0..90 {
                s.update(&Frame { state: st, ..Frame::default() });
            }
        }
    };
    for _ in 0..90 {
        s.update(&Frame::default());
    }
    wreck(&mut s);
    wreck(&mut s);
    assert_eq!((s.lives.lives, s.over()), (1, false));
    s.update(&Frame { hits: 1, ..Frame::default() });
    assert_eq!(s.score, 1000.0, "the first hit pays the damaged base");
    wreck(&mut s);
    assert!(s.over() && s.lives.lives == 0, "{:?}", s.finished_at);
    let o = root_text("out/resident/_unnamed/2cef8856.txt").map(|t| StrikeTable::from_overlay(&Setup::parse(&t)).unwrap());
    if let Some(tab) = o {
        let mut k = 0.0;
        let g = tab.generate(|| {
            k += 0.1;
            k
        });
        let f = s.finish(&g);
        assert_eq!((f.order.len(), f.scores.len(), f.score), (8, 8, 1000));
        assert!(f.order.iter().position(|&r| r == 0).unwrap() >= 6, "{:?}", f.order);
    }
}

#[test]
fn the_machine_walks_the_states_in_the_order_the_exe_logs() {
    let mut m = Machine::new();
    m.set_state_for_test(State::Intro);
    let mut i = Inputs { dt: 0.5, ..Inputs::default() };
    i.has_link = true;
    assert_eq!(m.step(&i), State::Intro);
    i.trigger = true;
    assert_eq!(m.step(&i), State::BombingRaceLeader);
    i.trigger = false;
    i.only_link = true;
    assert_eq!(m.step(&i), State::TravellingOnHelicopterOnlySpline);
    i.only_link = false;
    i.resume = true;
    assert_eq!(m.step(&i), State::BombingRaceLeader, "back to the previous state");
    m.set_state_for_test(State::FlyAway);
    i.resume = false;
    for _ in 0..3 {
        assert_eq!(m.step(&i), State::FlyAway);
    }
    assert_eq!(m.step(&i), State::Disabled, "after 2 s");
}
