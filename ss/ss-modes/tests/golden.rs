//! The Survival components against the original bytes run in `tools/vehicle/emu.py` (`tools/modes/golden_n32.py`, `specs/data/modes-golden-*.tsv`).
use ss_modes::convoy::{truck_speed, TruckSpeedConfig};
use ss_modes::survival::*;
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
fn countdown_matches_the_original() {
    let mut awards = 0;
    for (n, (i, o)) in rows(include_str!("../../../specs/data/modes-golden-countdown.tsv")).iter().enumerate() {
        let cfg = CountdownConfig {
            enabled: i["ien"] != 0,
            initial: f(i, "finit"),
            per_victim: (i["iwr"] != 0).then(|| f(i, "fwrt")),
            truck: (i["itr"] != 0).then(|| TruckAward { seconds: f(i, "ftrt"), reduction: f(i, "ftrr"), round_up: i["itrround"] }),
            barrel: (i["ibr"] != 0).then(|| f(i, "fbrr")),
            nemesis_destroyed: (i["ind"] != 0).then(|| f(i, "fndr")),
        };
        let racers: Vec<(bool, bool)> = (0..i["inrac"]).map(|q| (i["iamask"] >> q & 1 != 0, i["ibmask"] >> q & 1 != 0)).collect();
        let mut c = Countdown::new(cfg);
        c.remaining = f(i, "frem");
        c.previous = 1234.5;
        c.total_overtakes = i["itotal"] as i32;
        c.highest = i["ihigh"] as i32;
        c.update(&CountdownInput { dt: f(i, "fdt"), racing: i["ist6"] != 0, victims: i["ivict"] as i32, new_overtakes: i["idelta"] as i32, sudden_death: i["isd"] != 0, barrel_pickup: i["ibarrel"] != 0, racers: &racers });
        awards += (c.total_overtakes > i["ihigh"] as i32) as usize;
        assert_eq!(c.remaining.to_bits(), o["orem"], "row {n} remaining");
        assert_eq!(c.previous.to_bits(), o["oprev"], "row {n} previous");
        assert_eq!(c.wreck_award.to_bits(), o["owreck"], "row {n} wreck");
        assert_eq!((c.total_overtakes as u32, c.highest as u32), (o["ototal"], o["ohigh"]), "row {n} totals");
    }
    assert!(awards > 50, "{awards}");
}

#[test]
fn truck_award_table_follows_the_ninety_percent_decay() {
    let a = TruckAward { seconds: 10.0, reduction: 0.8999999, round_up: 1 };
    let t: Vec<i32> = (1..=12).map(|n| truck_award(a, n)).collect();
    assert_eq!(t, [10, 9, 9, 8, 7, 6, 6, 5, 5, 4, 4, 4]);
}

#[test]
fn lives_match_the_original() {
    let mut lost = 0;
    for (n, (i, o)) in rows(include_str!("../../../specs/data/modes-golden-lives.tsv")).iter().enumerate() {
        let cfg = LivesConfig { enabled: i["ien"] != 0, starting: 0, idle_while_countdown_runs: i["isd"] != 0, max_sudden_death: f(i, "fmaxsd"), damage_critical_message: i["idmg"] != 0, dnf_when_out: i["idnf"] != 0 };
        let mut l = Lives::new(cfg);
        l.lives = i["ilives"] as i32;
        l.out_of_lives = i["io6"] != 0;
        l.sudden_death = i["io19"] != 0;
        l.gated = i["io18"] != 0;
        l.sudden_timer = f(i, "fsdtimer");
        l.update(&LivesInput { dt: f(i, "fdt"), clock: f(i, "fclock"), state: i["istate"], previous_state: i["iprev"], respot_busy: i["iresp"] != 0, finished: i["idone"] != 0, countdown: f(i, "frem"), countdown_previous: f(i, "fcprev") });
        lost += (l.lives < i["ilives"] as i32) as usize;
        let got = [l.cfg.enabled, l.disqualified, l.out_of_lives, l.gated, l.sudden_death, l.sudden_death_begins, l.critical].map(u32::from);
        let want = ["o4", "o5", "o6", "o18", "o19", "o1a", "o20"].map(|k| o[k]);
        assert_eq!(got, want, "row {n}");
        assert_eq!(l.lives as u32, o["olives"], "row {n} lives");
        assert_eq!(l.sudden_timer.to_bits(), o["osdtimer"], "row {n} timer");
    }
    assert!(lost > 20, "{lost}");
}

#[test]
fn truck_score_matches_the_original() {
    let mut scored = 0;
    for (n, (i, o)) in rows(include_str!("../../../specs/data/modes-golden-truckscore.tsv")).iter().enumerate() {
        let mut t = TruckScore { enabled: i["ien"] != 0, base: f(i, "fbase"), per_overtake: f(i, "finc"), counted: i["ilast"] as i32 };
        let r = t.update(i["itotal"] as i32);
        assert_eq!(r.is_some() as u32, o["onscore"], "row {n}");
        if let Some((s, int)) = r {
            scored += 1;
            assert_eq!(s.to_bits(), o["fscore"], "row {n} score");
            assert_eq!(int as u32, o["oint"], "row {n} int");
        }
        assert_eq!(t.counted as u32, o["olast"], "row {n} counted");
    }
    assert!(scored > 100, "{scored}");
}

#[test]
fn distance_score_matches_the_original() {
    let mut scored = 0;
    for (n, (i, o)) in rows(include_str!("../../../specs/data/modes-golden-distscore.tsv")).iter().enumerate() {
        let mut d = DistanceScore { enabled: i["ien"] != 0, earn: f(i, "fearn"), every_m: f(i, "fevery"), counted: f(i, "flast") };
        let r = d.update(f(i, "fdist"), i["idis"] != 0);
        assert_eq!(r.is_some() as u32, o["onscore"], "row {n}");
        if let Some(s) = r {
            scored += 1;
            assert_eq!(s.to_bits(), o["fscore"], "row {n} score");
        }
        assert_eq!(d.counted.to_bits(), o["flastout"], "row {n} counted");
    }
    assert!(scored > 100, "{scored}");
}

#[test]
fn truck_speed_matches_the_original() {
    for (n, (i, o)) in rows(include_str!("../../../specs/data/modes-golden-truckspeed.tsv")).iter().enumerate() {
        let c = TruckSpeedConfig { drive: f(i, "fdrive"), slowdown: f(i, "fslow"), initial: f(i, "finit"), per_level: f(i, "fper"), max: f(i, "fmax"), boost: f(i, "fboost") };
        let got = truck_speed(&c, i["imode"], i["ilevel"] as i32, f(i, "fscale"), i["iflag"] != 0);
        assert_eq!(got.to_bits(), o["ospeed"], "row {n}");
    }
}

#[test]
fn survival_places_match_the_original() {
    for (n, (i, o)) in rows(include_str!("../../../specs/data/modes-golden-survplaces.tsv")).iter().enumerate() {
        let t = |p: &str| -> [f32; 8] { std::array::from_fn(|k| f(i, &format!("{p}.{k}"))) };
        let tables = PlaceTables { scores: [t("ft1"), t("ft2")], episode2: i["iep2"] as i32, randomness: f(i, "frand") };
        let mut k = 0;
        let got = tables.generate(i["iepisode"] as i32, || {
            k += 1;
            f(i, &format!("fr.{}", k - 1))
        });
        let want: [u32; 8] = std::array::from_fn(|k| o[&format!("fo.{k}")]);
        assert_eq!(got.map(f32::to_bits), want, "row {n}");
    }
}

fn pool_of(initial: i32, rate: f32, max: i32, fire: (f32, f32, f32)) -> ss_modes::convoy::Pool {
    ss_modes::convoy::Pool { initial_amount: initial, increase_per_level: rate, maximum: max, fire_initial: fire.0, fire_decrease_per_level: fire.1, fire_minimum: fire.2 }
}

#[test]
fn barrel_counts_match_the_original() {
    for (n, (i, o)) in rows(include_str!("../../../specs/data/modes-golden-barrelcount.tsv")).iter().enumerate() {
        let p = pool_of(i["iinit"] as i32, f(i, "frate"), i["imax"] as i32, (0.0, 0.0, 0.0));
        assert_eq!(p.number_to_throw(i["ilevel"] as i32) as u32, o["onumber"], "row {n}");
    }
}

#[test]
fn barrel_pool_readiness_and_end_match_the_original() {
    for (n, (i, o)) in rows(include_str!("../../../specs/data/modes-golden-barrelready.tsv")).iter().enumerate() {
        let p = pool_of(0, 0.0, 0, (f(i, "ffi"), f(i, "ffd"), f(i, "ffm")));
        let sd = i["isd"] != 0;
        let level = ss_modes::convoy::Pool::pool_level(i["ilevel"] as i32, i["igain"] as i32, sd);
        assert_eq!(u32::from(p.ready(f(i, "fclock"), level, sd)), o["oready"], "ready row {n}");
    }
    for (n, (i, o)) in rows(include_str!("../../../specs/data/modes-golden-barrelend.tsv")).iter().enumerate() {
        let p = pool_of(i["iinit"] as i32, f(i, "frate"), i["imax"] as i32, (0.0, 0.0, 0.0));
        let sd = i["isd"] != 0;
        let level = ss_modes::convoy::Pool::pool_level(i["ilevel"] as i32, i["igain"] as i32, sd);
        assert_eq!(u32::from(p.exhausted(i["ithrown"] as i32, level)), o["oend"], "end row {n}");
    }
}

#[test]
fn the_progress_target_test_matches_the_original() {
    let mut yes = 0;
    for (n, (i, o)) in rows(include_str!("../../../specs/data/modes-golden-target.tsv")).iter().enumerate() {
        let got = ss_modes::barrels::target_in_range(i["imode"], f(i, "fp"), f(i, "flen"), f(i, "fmin"), f(i, "fmax"));
        assert_eq!(u32::from(got), o["ovalid"], "row {n}");
        yes += usize::from(got);
    }
    assert!(yes > 100, "{yes}");
}
