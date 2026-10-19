//! The engine sound of the AI cars (docs/42 section 9, task G23), rendered offline to `out/audio-ai/*.wav` and measured by
//! `specs/checks/check_g23_ai_audio.py`. Nothing is played on a speaker.
mod common;
use ss_assets::ark::ArkSource;
use ss_audio::ai_engine::{event_path, pick_names, AI_NAMES, SEED};
use ss_audio::events::EventBank;
use ss_audio::feed::{AiFx, Feed};
use ss_audio::game::{GameAudio, Sfx, SoundSet};
use ss_audio::music::Music;
use ss_audio::spatial::Listener;
use ss_audio::wav::wav_bytes;
use ss_sandbox::archives::Archives;
use std::path::PathBuf;

const RATE: u32 = 44100;
const DT: f32 = 1.0 / 60.0;

fn archives(r: &dyn ArkSource) -> Archives<'_> {
    Archives { resident: r, main: r, statics: r, stream: r }
}

fn director(a: &Archives, names: &[&str]) -> (GameAudio, Vec<String>) {
    let mut bank = EventBank::new();
    let mut notes = Vec::new();
    for n in names {
        let stem = n.to_ascii_lowercase();
        let (Some(fev), Some(fsb)) = (ss_sandbox::archives::entry(a.resident, &format!("audio/release/vehicles/cpu/{stem}.fev")), ss_sandbox::archives::entry(a.resident, &format!("audio/release/vehicles/cpu/{stem}.fsb"))) else {
            notes.push(format!("{n}: absent"));
            continue;
        };
        if let Err(e) = bank.add_project(&fev).and_then(|_| bank.add_bank(&stem, fsb)) {
            notes.push(e);
        }
    }
    let mut sounds = SoundSet::stand_ins(RATE);
    for k in [Sfx::Engine, Sfx::Wind, Sfx::Skid, Sfx::Ambience] {
        sounds.sounds.remove(&k);
    }
    let mut g = GameAudio::new(RATE, sounds, Music::default());
    g.use_event_bank(bank);
    g.use_ai_engines(names.iter().map(|s| s.to_string()).collect());
    g.event_log = Some(Vec::new());
    (g, notes)
}

fn car(pos: [f32; 3], mph: f32) -> AiFx {
    AiFx { rolling: false, takedown: false, pos, speed_sum: 0.0, speed_mph: mph }
}

fn feed(cars: Vec<AiFx>) -> Feed {
    Feed { dt: DT, listener: Listener { pos: [0.0; 3], right: [1.0, 0.0, 0.0], vel: [0.0; 3] }, listener_forward: [0.0, 0.0, 1.0], ai_cars: cars, ..Feed::default() }
}

fn tick(g: &mut GameAudio, f: &Feed, out: &mut Vec<f32>) {
    let mut buf = vec![0.0f32; 2 * (RATE as usize / 60)];
    g.update(f);
    g.mixer.lock().unwrap().render(&mut buf);
    out.extend_from_slice(&buf);
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

fn save(name: &str, samples: &[f32]) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../out/audio-ai");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{name}.wav")), wav_bytes(samples, 2, RATE)).unwrap();
}

#[test]
fn the_22_recordings_exist_and_the_database_spells_them_the_same() {
    let Some(data) = common::game_data() else { return eprintln!("game data absent: skipped") };
    let resident = common::resident(&data);
    let a = archives(&resident);
    let (g, notes) = director(&a, &AI_NAMES);
    // the list of the executable holds one recording that the archive lacks: a car that picks it has no event and stays silent
    assert_eq!(notes, ["Truck_07: absent"]);
    let bank = g.event_bank().unwrap();
    let mut shown = Vec::new();
    for n in AI_NAMES.iter().filter(|n| **n != "Truck_07") {
        let law = bank.voice_law(&event_path(n)).unwrap_or_else(|| panic!("{n}: no event"));
        assert_eq!((law.inner, law.outer, law.response, law.at_inner, law.at_outer, law.omni_inner, law.omni_outer, law.doppler_range), (5.0, 50.0, 1, 1.0, 0.0, 0.5, 0.0, 0.0), "{n}");
        shown.push(format!("{n}:{}", bank.has_event(&event_path(n))));
    }
    println!("FIG ai.events={}", shown.join(","));
    // every recording decodes to a mono clip that loops as a whole
    let mut bank = EventBank::new();
    for n in AI_NAMES.iter().filter(|n| **n != "Truck_07") {
        let stem = n.to_ascii_lowercase();
        bank.add_project(&ss_sandbox::archives::entry(&resident, &format!("audio/release/vehicles/cpu/{stem}.fev")).unwrap()).unwrap();
        bank.add_bank(&stem, ss_sandbox::archives::entry(&resident, &format!("audio/release/vehicles/cpu/{stem}.fsb")).unwrap()).unwrap();
    }
    let mut lens = Vec::new();
    for n in AI_NAMES.iter().filter(|n| **n != "Truck_07") {
        let shots = bank.start_fixed(&event_path(n), &[]);
        assert_eq!(shots.len(), 1, "{n}: one recording");
        let (s, c) = &shots[0];
        assert!(s.looped && c.channels == 1 && c.rate == 44100 && (s.gain - 1.0).abs() < 1e-6 && s.pitch == 1.0, "{n}");
        lens.push(format!("{n}:{:.3}", c.frames() as f32 / c.rate as f32));
    }
    println!("FIG ai.clips={}", lens.join(","));
    // the AudioFile attribute of every car of the database that names an AI recording spells it as the list does
    let db = String::from_utf8_lossy(&ss_sandbox::archives::entry(&resident, "vehicles/vehicledatabase.xml").unwrap()).into_owned();
    let mut spelled = std::collections::BTreeSet::new();
    for row in db.lines().filter(|l| l.contains("AudioFile=\"")) {
        let v = row.split("AudioFile=\"").nth(1).unwrap().split('"').next().unwrap();
        if let Some(n) = AI_NAMES.iter().find(|n| n.eq_ignore_ascii_case(v)) {
            assert_eq!(*n, v, "database spelling");
            spelled.insert(v.to_owned());
        }
    }
    println!("FIG ai.database_names_in_list={}", spelled.len());
}

#[test]
fn picks_for_every_human_car() {
    let Some(data) = common::game_data() else { return eprintln!("game data absent: skipped") };
    let resident = common::resident(&data);
    let a = archives(&resident);
    let db = String::from_utf8_lossy(&ss_sandbox::archives::entry(&resident, "vehicles/vehicledatabase.xml").unwrap()).into_owned();
    let cars: Vec<&str> = db.split("<Car ID=\"").skip(1).filter_map(|r| r.split('"').next()).collect();
    let mut rows = Vec::new();
    for c in &cars {
        let human = ss_sandbox::audio::audio_file_cased(&a, c).unwrap();
        let mut rng = SEED;
        let p = pick_names(&mut rng, &[human.as_str()], 7);
        assert!(!p.contains(&human.as_str()));
        rows.push(format!("{human}={}", p.join("+")));
    }
    rows.sort();
    rows.dedup();
    println!("FIG ai.picks={}", rows.join(";"));
}

#[test]
fn the_distance_law_scales_the_rendered_loop() {
    let Some(data) = common::game_data() else { return eprintln!("game data absent: skipped") };
    let resident = common::resident(&data);
    let a = archives(&resident);
    let mut table = Vec::new();
    let mut base = 0.0;
    for d in [0.0f32, 2.5, 5.0, 10.0, 20.0, 27.5, 35.0, 45.0, 50.0, 60.0] {
        let (mut g, _) = director(&a, &["Muscle_25"]);
        let law = g.event_bank().unwrap().voice_law(&event_path("Muscle_25")).unwrap();
        let mut out = Vec::new();
        // the car is straight ahead (z), so the pan is 0 and the level is the volume alone; 100 mph keeps the speed term at 1
        for _ in 0..30 {
            tick(&mut g, &feed(vec![car([0.0, 0.0, d], 100.0)]), &mut out);
        }
        let level = rms(&out[out.len() / 2..]);
        if d == 0.0 {
            base = level;
        }
        table.push(format!("{d}:{:.6}:{:.6}", level / base, law.gain(d)));
        assert!((level / base - law.gain(d)).abs() < 2e-3, "d {d}: {} vs {}", level / base, law.gain(d));
    }
    println!("FIG ai.distance={}", table.join(","));
}

#[test]
fn the_volume_follows_the_speed_and_a_wrecked_car_goes_silent() {
    let Some(data) = common::game_data() else { return eprintln!("game data absent: skipped") };
    let resident = common::resident(&data);
    let a = archives(&resident);
    // fresh director per case, 3 s at a constant speed (the smoothing starts at 1 and has converged), level of the last 0.5 s against the 100 mph case
    let level = |mph: f32, wrecked: bool| {
        let (mut g, _) = director(&a, &["Supercar_04"]);
        let mut c = car([0.0, 0.0, 6.0], mph);
        c.rolling = wrecked;
        let mut out = Vec::new();
        for _ in 0..180 {
            tick(&mut g, &feed(vec![c]), &mut out);
        }
        rms(&out[out.len() - 2 * 735 * 30..])
    };
    let full = level(100.0, false);
    let mut rows = Vec::new();
    for mph in [0.0, 6.25, 12.5, 18.75, 25.0, 40.0, 100.0] {
        let r = level(mph, false) / full;
        rows.push(format!("{mph}:{r:.5}"));
        assert!((r - (mph * 0.04f32).min(1.0)).abs() < 2e-3, "{mph}: {r}");
    }
    let wrecked = level(60.0, true) / full;
    println!("FIG ai.speed={},wrecked60:{wrecked:.5}", rows.join(","));
    assert!(wrecked < 2e-3);
    // the fade itself: a car that starts at 1 and stands still follows exp(-4 t)
    let (mut g, _) = director(&a, &["Supercar_04"]);
    let mut out = Vec::new();
    for _ in 0..120 {
        tick(&mut g, &feed(vec![car([0.0, 0.0, 6.0], 0.0)]), &mut out);
    }
    save("speed", &out);
}

#[test]
fn seven_cars_seven_distinct_events_and_a_pass_by() {
    let Some(data) = common::game_data() else { return eprintln!("game data absent: skipped") };
    let resident = common::resident(&data);
    let a = archives(&resident);
    let mut rng = SEED;
    let picked = pick_names(&mut rng, &["Supercar_04"], 7);
    let (mut g, notes) = director(&a, &picked);
    assert!(notes.is_empty());
    let mut out = Vec::new();
    let cars: Vec<AiFx> = (0..7).map(|k| car([k as f32 * 4.0 - 12.0, 0.0, 15.0], 90.0)).collect();
    for _ in 0..60 {
        tick(&mut g, &feed(cars.clone()), &mut out);
    }
    let log = g.event_log.as_ref().unwrap();
    let last: Vec<&str> = log.iter().rev().take(7).map(|e| e.path.as_str()).collect();
    let mut s = last.clone();
    s.sort();
    s.dedup();
    println!("FIG ai.seven={}", picked.join("+"));
    assert_eq!(s.len(), 7, "{last:?}");
    save("grid", &out);

    // one car passes the listener at 60 mph along z, 8 m to the side
    let (mut g, _) = director(&a, &["Truck_08"]);
    let mut out = Vec::new();
    let v = 60.0 / 2.2374146;
    for k in 0..360 {
        let z = -90.0 + v * (k as f32 * DT);
        tick(&mut g, &feed(vec![car([8.0, 0.0, z], 60.0)]), &mut out);
    }
    save("passby", &out);
    let (l, r): (Vec<f32>, Vec<f32>) = (out.iter().step_by(2).copied().collect(), out.iter().skip(1).step_by(2).copied().collect());
    // the car comes from behind (z < 0) towards +z on the right of a listener facing +z: loudest around z = 0, mostly in the right channel
    let win = RATE as usize / 10;
    let peak_at = (0..l.len() / win).max_by(|&i, &j| rms(&l[i * win..(i + 1) * win]).total_cmp(&rms(&l[j * win..(j + 1) * win]))).unwrap();
    println!("FIG ai.passby=peak_window_s={:.1} rms_l={:.5} rms_r={:.5}", peak_at as f32 * 0.1, rms(&l), rms(&r));
    assert!(rms(&r) > rms(&l));
}

#[test]
fn the_listeners_focus_dims_a_voice_outside_its_cone() {
    let Some(data) = common::game_data() else { return eprintln!("game data absent: skipped") };
    let resident = common::resident(&data);
    let a = archives(&resident);
    let gain_at = |pos: [f32; 3]| {
        let (mut g, _) = director(&a, &["Muscle_05"]);
        let mut out = Vec::new();
        tick(&mut g, &feed(vec![car(pos, 100.0)]), &mut out);
        g.event_log.as_ref().unwrap().last().unwrap().shots[0].3
    };
    // the logged gain is the recording's gain x the AI volume x the distance law x the focus factor
    let law_gain = |d: f32| (1.0 - (d - 5.0) / 45.0).powi(2);
    let rows: Vec<(f32, f32, f32)> = [(20.0, 0.0), (20.0, 90.0), (20.0, 180.0), (40.0, 90.0), (4.0, 180.0)]
        .iter()
        .map(|&(d, az): &(f32, f32)| {
            let g = gain_at([d * az.to_radians().sin(), 0.0, d * az.to_radians().cos()]);
            (d, az, g / law_gain(d.max(5.0)))
        })
        .collect();
    println!("FIG ai.focus={}", rows.iter().map(|r| format!("{}@{}:{:.5}", r.0, r.1, r.2)).collect::<Vec<_>>().join(","));
    let minus3 = 10f32.powf(-3.0 / 20.0);
    assert!((rows[0].2 - 1.0).abs() < 1e-5, "straight ahead: inside the cone");
    assert!((rows[1].2 - (minus3 + (1.0 - minus3) * 0.5)).abs() < 1e-4, "20 m to the side: halfway between the sphere radii");
    assert!((rows[3].2 - minus3).abs() < 1e-4, "beyond 30 m and outside the cone");
    assert!((rows[4].2 - 1.0).abs() < 1e-5, "inside 10 m the sphere keeps full focus");
}

#[test]
fn rolling_ai_cars_follow_their_own_law_only_with_the_option() {
    let Some(data) = common::game_data() else { return eprintln!("game data absent: skipped") };
    let resident = common::resident(&data);
    let gains = |option: bool| {
        let mut bank = EventBank::new();
        for p in ["genericpowerplays/genericpowerplays"] {
            bank.add_project(&ss_sandbox::archives::entry(&resident, &format!("audio/release/{p}.fev")).unwrap()).unwrap();
            bank.add_bank("genericpowerplays", ss_sandbox::archives::entry(&resident, &format!("audio/release/{p}.fsb")).unwrap()).unwrap();
        }
        let mut sounds = SoundSet::stand_ins(RATE);
        for k in [Sfx::Engine, Sfx::Wind, Sfx::Skid, Sfx::Ambience] {
            sounds.sounds.remove(&k);
        }
        let mut g = GameAudio::new(RATE, sounds, Music::default());
        g.use_event_bank(bank);
        if option {
            g.use_ai_engines(Vec::new());
        }
        g.event_log = Some(Vec::new());
        let mut c = car([0.0, 0.0, 40.0], 50.0);
        c.rolling = true;
        c.speed_sum = 20.0;
        let mut out = Vec::new();
        for _ in 0..3 {
            tick(&mut g, &feed(vec![c]), &mut out);
        }
        let log = g.event_log.unwrap();
        let first = |name: &str| log.iter().find(|e| e.path.contains(name)).and_then(|e| e.shots.first()).map(|s| s.3);
        (first("AI_CAR/CRASH"), first("AI_CAR/ROLL"))
    };
    let (off, on) = (gains(false), gains(true));
    let law = 1.0 - (40.0 - 15.0) / (80.0 - 15.0);
    println!("FIG ai.roll off={off:?} on={on:?} law={law:.5}");
    let (crash_on, roll_on) = (on.0.unwrap(), on.1.unwrap());
    let (crash_off, roll_off) = (off.0.unwrap(), off.1.unwrap());
    // the shot gains also carry the recording's own gain, so compare the two settings
    assert!((crash_on / crash_off - law).abs() < 1e-4, "{crash_on} {crash_off}");
    assert!((roll_on / roll_off - law / (1.0 - 39.0 / 9999.0)).abs() < 1e-3, "{roll_on} {roll_off}");
}
