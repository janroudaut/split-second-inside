//! The wreck and respot chain against the original bytes run in `tools/vehicle/emu.py` (`tools/modes/golden_e34.py`, `specs/data/modes-golden-*.tsv`).
use ss_modes::wreck::*;
use std::collections::HashMap;

type Map = HashMap<String, u32>;

fn rows(text: &str) -> Vec<(Map, Map)> {
    let kv = |s: &str| -> Map { s.split_whitespace().map(|t| t.split_once('=').map(|(k, v)| (k.to_string(), u32::from_str_radix(v, 16).unwrap())).unwrap()).collect() };
    text.lines().map(|l| l.strip_prefix("in ").unwrap().split_once(" => ").map(|(i, o)| (kv(i), kv(o))).unwrap()).collect()
}

fn f(m: &Map, k: &str) -> f32 {
    f32::from_bits(m[k])
}

fn times(i: &Map) -> WreckTimes {
    WreckTimes { human: f(i, "fhuman"), ai: f(i, "fai"), scale: std::array::from_fn(|k| f(i, &format!("fs{k}"))), rolling_mph: 0.0 }
}

#[test]
fn wreck_time_matches_the_original() {
    let mut scaled = 0;
    for (n, (i, o)) in rows(include_str!("../../../specs/data/modes-golden-wrecktime.tsv")).iter().enumerate() {
        let t = times(i).time(i["irank"], i["iai"] != 0);
        scaled += (i["irank"] < 8) as usize;
        assert_eq!(t.to_bits(), o["ftime"], "row {n}");
    }
    assert!(scaled > 400, "{scaled}");
}

#[test]
fn human_trigger_matches_the_original() {
    let (mut timed, mut by_cam) = (0, 0);
    for (n, (i, o)) in rows(include_str!("../../../specs/data/modes-golden-humandue.tsv")).iter().enumerate() {
        let t = times(i);
        let cam = camera::Flags { take_down_or_rubber_neck: false, new_crash: i["icrash"] != 0, wait_for_respot: i["iwait"] != 0, take_down_ready: i["itake"] != 0 };
        let ai = i["iishuman"] == 0;
        let due = timed_out(&t, ai, i["irank"], f(i, "ft"), cam);
        timed += due as usize;
        assert_eq!(due as u32, o["odue"], "row {n} 0x4399a0");
        let human = timed_out(&t, ai, i["irank"], f(i, "ft"), cam) || cam.wait_for_respot || cam.take_down_ready;
        by_cam += (human && !due) as usize;
        assert_eq!(human as u32, o["ohuman"], "row {n} 0x43a420");
        if !ai {
            assert_eq!(human_due(&t, i["irank"], f(i, "ft"), cam), human);
        }
    }
    assert!(timed > 100 && by_cam > 100, "{timed} {by_cam}");
}

#[test]
fn rider_machine_matches_the_original() {
    let mut seen = std::collections::BTreeSet::new();
    for (n, (i, o)) in rows(include_str!("../../../specs/data/modes-golden-rider.tsv")).iter().enumerate() {
        let mut r = Rider { state: i["istate"], time: f(i, "ftimer"), crash_pos: [0.0; 3], performing: false };
        let input = RiderIn {
            racing_word: i["ip0"],
            phase: i["iphase"],
            crash: i["icrash"] != 0,
            started: i["istarted"] != 0,
            crash_pos: [f(i, "fp0"), f(i, "fp1"), f(i, "fp2")],
            out_of_lives: i["idnf"] != 0,
            lives_gate: i["ilv4"] != 0,
            lives_out: i["ilv6"] != 0,
            human: i["ic"] != 0,
            remote: i["id"] != 0,
            hide: i["ie"] != 0,
            camera_object: i["icam"] != 0,
            net_mode: i["imode"],
            flag51: i["iflag51"] != 0,
            events_ok: i["iokh"] != 0,
        };
        let fx = r.update(&input);
        seen.insert((i["istate"], r.state));
        assert_eq!(r.state, o["ostate"], "row {n} state");
        assert_eq!(r.time.to_bits(), o["otimer"], "row {n} timer");
        assert_eq!(r.performing as u32, o["oflag"], "row {n} flag");
        assert_eq!((fx.camera_calls, fx.logs, fx.events), (o["ocamcalls"], o["onlogs"], o["onevents"]), "row {n} effects");
    }
    assert!(seen.len() >= 15, "{seen:?}");
}

#[test]
fn forced_respot_matches_the_original() {
    let (mut yes, mut ww) = (0, 0);
    for (n, (i, o)) in rows(include_str!("../../../specs/data/modes-golden-forced.tsv")).iter().enumerate() {
        let c = ForcedConfig { wrong_way_s: f(i, "fwwt"), manual: i["imanual"] != 0, wrong_way_disabled: i["idisabled"] != 0, debug_3a: i["idbg20"] != 0 };
        let input = ForcedIn {
            request: i["ivi39"] != 0,
            vehicle_18: i["ivi18"] != 0,
            vehicle_3a: i["ivi3a"] != 0,
            vehicle_3b: i["ivi3b"] != 0,
            vehicle_3c: i["ivi3c"] != 0,
            wrong_way_5: i["iww5"] != 0,
            wrong_way_s: f(i, "fwwtime"),
            y: f(i, "fy"),
            rider_state: i["ivs"],
            rider_performing: i["iperf"] != 0,
            racing_word: i["ip0"],
            remote: i["iind"] != 0,
            manual_button: i["iin12"] != 0,
            race_over: i["iover"] != 0,
            progress_53c: f(i, "f53c"),
        };
        let (forced, wrong_way) = forced(&c, &input);
        yes += forced as usize;
        ww += wrong_way as usize;
        assert_eq!((forced as u32, wrong_way as u32), (o["oforced"], o["owrongway"]), "row {n}");
    }
    assert!(yes > 800 && ww > 150, "{yes} {ww}");
}

#[test]
fn new_crash_next_matches_the_original() {
    let mut seen = std::collections::BTreeMap::new();
    for (n, (i, o)) in rows(include_str!("../../../specs/data/modes-golden-newcrash.tsv")).iter().enumerate() {
        let next = new_crash_next(&NewCrashIn {
            done: i["idone"] != 0,
            first: i["ifirst"] != 0,
            seconds: f(i, "ftimer"),
            ctx_100: i["ic100"] != 0,
            ctx_102: i["ic102"] != 0,
            ctx_1a0: i["ic1a0"] != 0,
            outro_tag: i["ioutro"] != 0,
            intro_tag: i["iintro"] != 0,
        });
        *seen.entry(next).or_insert(0) += 1;
        assert_eq!(next, o["onext"], "row {n}");
    }
    assert_eq!(seen.len(), 3, "{seen:?}");
}

fn run(times: WreckTimes, crash_at: usize, ticks: usize) -> Vec<(usize, Out)> {
    let mut w = Wreck::new(times, ForcedConfig { wrong_way_s: 6.0, manual: false, wrong_way_disabled: false, debug_3a: false });
    let mut log: Vec<(usize, Out)> = Vec::new();
    let mut crash = false;
    for k in 0..ticks {
        crash = if k == crash_at { true } else if log.last().is_some_and(|(_, o)| o.perform) { false } else { crash };
        let out = w.update(&Frame { dt: 1.0 / 60.0, crash, racing: true, rank: 0, forced: ForcedIn { y: 5.0, ..ForcedIn::default() }, ..Frame::default() });
        if log.last().is_none_or(|(_, o)| (o.state, o.started, o.perform) != (out.state, out.started, out.perform)) {
            log.push((k, out));
        }
    }
    log
}

#[test]
fn a_wreck_is_respotted_when_the_crash_camera_hands_over_not_when_the_wreck_time_runs_out() {
    let times = WreckTimes { human: 1.5, ai: 2.0, scale: [1.0; 8], rolling_mph: 70.0 };
    let log = run(times, 10, 600);
    let at = |s: u32, started: bool, perform: bool| log.iter().find(|(_, o)| o.state == s && o.started == started && o.perform == perform).map(|(k, _)| *k);
    let crashing = at(rider::CRASHING, false, false).unwrap();
    let started = log.iter().find(|(_, o)| o.started).map(|(k, _)| *k).unwrap();
    let performing = at(rider::PERFORM_RESPOT, false, true).or_else(|| log.iter().find(|(_, o)| o.perform).map(|(k, _)| *k)).unwrap();
    assert_eq!(crashing, 10);
    let secs = |a: usize, b: usize| (b - a) as f32 / 60.0;
    assert!((secs(crashing, started) - CRASH_CAMERA_MAX_S).abs() < 0.1, "{}", secs(crashing, started));
    assert!((secs(started, performing) - 0.5).abs() < 0.1, "{}", secs(started, performing));
    assert_eq!(log.last().unwrap().1.state, rider::ON_TRACK);
}

#[test]
fn without_a_crash_camera_the_wreck_time_decides() {
    let w = WreckTimes { human: 3.0, ai: 2.0, scale: [1.0; 8], rolling_mph: 70.0 };
    assert!(!human_due(&w, 0, 2.99, camera::Flags::default()) && human_due(&w, 0, 3.01, camera::Flags::default()));
    assert!(!human_due(&w, 0, 9.0, camera::Flags::of(camera::NEW_CRASH, false)));
    assert!(human_due(&w, 0, 0.1, camera::Flags::of(camera::WAIT_FOR_RESPOT, false)));
    assert!(human_due(&w, 0, 0.1, camera::Flags::of(camera::TAKE_DOWN, true)) && !human_due(&w, 0, 0.1, camera::Flags::of(camera::TAKE_DOWN, false)));
}

#[test]
fn human_respot_speed_matches_the_original() {
    let (mut over, mut led) = (0, 0);
    for (n, (i, o)) in rows(include_str!("../../../specs/data/modes-golden-humanspeed.tsv")).iter().enumerate() {
        let t = WreckTimes { human: 0.0, ai: 0.0, scale: [0.0; 8], rolling_mph: f(i, "fmph") };
        let lead = (i["iflag"] != 0).then(|| (f(i, "f44"), f(i, "ftw")));
        let (v, used) = human_speed(&t, f(i, "foverride"), lead);
        over += used as usize;
        led += (lead.is_some() && !used) as usize;
        assert_eq!((v.to_bits(), used as u32), (o["fspeed"], o["oused"]), "row {n}");
    }
    assert!(over > 300 && led > 150, "{over} {led}");
}

#[test]
fn ai_gate_matches_the_original() {
    let (mut go, mut acc) = (0, [0; 3]);
    for (n, (i, o)) in rows(include_str!("../../../specs/data/modes-golden-aigate.tsv")).iter().enumerate() {
        let times = WreckTimes { human: 3.0, ai: f(i, "fwai"), scale: [1.0; 8], rolling_mph: 0.0 };
        let cfg = AiGateConfig { pop_out: i["ipopout"] != 0, pop_in: i["ipopin"] != 0, max_delay_s: f(i, "fd0"), extra_s: f(i, "fd4"), near_max_s: f(i, "fd8"), near_min_s: 0.75, near_arc: 30.0, curv_dist: [10.0, 50.0, 100.0], curv_weight: [0.5, 0.3, 0.2], curve: Vec::new(), curve_max: 1.0, curve_scale: 1.0 };
        let others: Vec<Other> = (0..i["icnt"]).filter(|&k| k != i["ime"]).enumerate().map(|(q, _)| Other { state: i[&format!("ost{q}")], started: i[&format!("ostarted{q}")] != 0, since_respot_s: f(i, &format!("fsince{q}")) }).collect();
        let cam = camera::Flags { new_crash: i["icrashcam"] != 0, ..camera::Flags::default() };
        let ai = i["ihuman"] == 0;
        let input = AiGateIn {
            take_down_or_rubber_neck: i["ivi3e"] != 0,
            others: &others,
            ai,
            timed_out: timed_out(&times, ai, i["irank"], f(i, "ft"), cam),
            victim: i["ivictim"] != 0,
            in_view: i["ipc"] != 0,
            in_view_s: f(i, "fps"),
            view: f(i, "fview"),
            has_link: i["ilink"] != 0,
            near_player: i["inear"] != 0,
        };
        let mut g = AiGate { pop_out_s: f(i, "facc0"), pop_in_s: f(i, "facc1"), near_player_s: f(i, "facc2") };
        let go_now = g.update(&cfg, &input, f(i, "fdt"));
        go += go_now as usize;
        for (k, v) in [g.pop_out_s, g.pop_in_s, g.near_player_s].into_iter().enumerate() {
            acc[k] += (v.to_bits() != i[&format!("facc{k}")]) as usize;
        }
        assert_eq!(go_now as u32, o["ogo"], "row {n}");
        assert_eq!([g.pop_out_s.to_bits(), g.pop_in_s.to_bits(), g.near_player_s.to_bits()], [o["facc0"], o["facc1"], o["facc2"]], "row {n} accumulators");
    }
    assert!(go > 100 && acc.iter().all(|&a| a > 20), "{go} {acc:?}");
}
