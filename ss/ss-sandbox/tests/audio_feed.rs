//! Sound feed on a real level (skipped without the game folder): countdown edges, engine RPM from the car's gear tables, tyre slip,
//! impacts, and the director rendering the feed offline.
mod common;
use ss_assets::ark::ArkSource;
use ss_audio::feed::Feed;
use ss_audio::game::{GameAudio, SoundSet};
use ss_audio::music::Music;
use ss_driving::car::Controls;
use ss_sandbox::audio::Feeder;
use ss_sandbox::{Archives, Options, Session};

macro_rules! session_or_skip {
    ($o:expr) => {{
        let Some(data) = common::game_data() else { return eprintln!("game data absent: skipped") };
        let resident = common::resident(&data);
        let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == $o.level).unwrap();
        let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
        let s = Session::new(&a, &$o).unwrap();
        let f = Feeder::new(&a, &$o.car);
        (s, f)
    }};
}

#[test]
fn the_feed_follows_a_race_start_and_a_drive() {
    let o = Options { race: true, ..Options::default() };
    let (mut s, mut feeder) = session_or_skip!(o);
    println!("FIG audio.gear_files={:?}", feeder.sources);
    assert_eq!(feeder.sources.len(), 3, "engine states, the type file and the car file of its AudioFile bundle: {:?}", feeder.sources);
    let mut audio = GameAudio::new(44100, SoundSet::stand_ins(44100), Music::default());
    let mut out = vec![0.0f32; 2 * 735];
    let (mut peak, mut max_rpm, mut max_skid, mut impacts, mut countdowns, mut racing_seen) = (0.0f32, 0.0f32, 0.0f32, 0, Vec::new(), false);
    for k in 0..60 * 30 {
        let steer = if k > 60 * 9 && (k / 45) % 2 == 0 { 1.0 } else { 0.0 };
        let c = Controls { steer, throttle: 1.0, brake: 0.0, handbrake: false };
        s.tick(&c);
        let f: Feed = feeder.feed(&s, c.throttle, Vec::new()).unwrap();
        if f.countdown.is_some() && countdowns.last() != f.countdown.as_ref() {
            countdowns.push(f.countdown.unwrap());
        }
        racing_seen |= f.racing;
        max_rpm = max_rpm.max(f.rpm);
        max_skid = max_skid.max(f.skid);
        impacts += f.impacts.len();
        assert_eq!(Feed::unpack(&f.pack()).unwrap(), f);
        audio.update(&f);
        audio.mixer.lock().unwrap().render(&mut out);
        peak = out.iter().fold(peak, |a, x| a.max(x.abs()));
    }
    println!("FIG audio.countdown={countdowns:?} audio.max_rpm={max_rpm:.0} audio.max_skid={max_skid:.2} audio.impacts={impacts} audio.peak={peak:.3} audio.played={:?}", audio.stats.played);
    assert_eq!(countdowns, [3, 2, 1]);
    assert!(racing_seen && max_rpm > 3000.0 && max_rpm <= 6000.0 && peak > 0.05 && peak < 1.5);
    assert_eq!(audio.stats.played["countdown_beep"], 3);
    assert_eq!(audio.stats.played["go_beep"], 1);
}

#[test]
fn powerplay_audio_entries_name_events_of_the_fev_projects() {
    use ss_audio::bank::{Catalog, Found};
    use ss_level::description::LevelArchives;
    use ss_powerplay::library::Library;
    let Some(data) = common::game_data() else { return eprintln!("game data absent: skipped") };
    let pp: Vec<_> = common::all_arks(&data).into_iter().filter(|a| a.path.file_name().is_some_and(|n| n.to_string_lossy().ends_with("powerplays.ark"))).collect();
    let resident = common::resident(&data);
    let mut names = std::collections::BTreeSet::new();
    let mut entries = 0;
    for (name, main, _st, stream) in common::levels(&data).iter() {
        let a = LevelArchives { name, main, stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&resident) };
        for sub in ['a', 'b', 'c', 'd'] {
            let Ok(lib) = Library::build(&a, sub) else { continue };
            entries += lib.timelines.values().flat_map(|t| t.effects.iter()).filter(|e| e.kind == 8).count();
            names.extend(ss_sandbox::audio::powerplay_sound_names(&lib));
        }
    }
    let release = data.join("audio/release");
    let fevs = ["collision/debug_collision.fev", "genericpowerplays/debug_genericpowerplays.fev", "global/global_streamed.fev", "menu/frontendmenu.fev", "music/music.fev", "particles/debug_particles.fev", "surface/debug_surface.fev"]
        .iter()
        .map(|f| ss_audio_formats::Fev::parse(&std::fs::read(release.join(f)).unwrap()).unwrap())
        .collect();
    let cat = Catalog::new(fevs);
    let (mut wave, mut leaf, mut none) = (0, 0, Vec::new());
    for n in &names {
        match cat.locate(n) {
            Found::Wave { .. } => wave += 1,
            Found::Leaf { .. } => leaf += 1,
            Found::None => none.push(n.clone()),
        }
    }
    println!("FIG powerplay_audio.entries={entries} distinct_names={} wave={wave} leaf={leaf} none={}", names.len(), none.len());
    assert!(entries > 0 && !names.is_empty() && wave + leaf > 0);
}

#[test]
fn a_running_powerplay_emits_audio_cues_that_the_director_plays() {
    use ss_audio::feed::Cue;
    use ss_level::description::LevelArchives;
    use ss_powerplay::library::Library;
    use ss_powerplay::runner::Runner;
    let Some(data) = common::game_data() else { return eprintln!("game data absent: skipped") };
    let pp: Vec<_> = common::all_arks(&data).into_iter().filter(|a| a.path.file_name().is_some_and(|n| n.to_string_lossy().ends_with("powerplays.ark"))).collect();
    let resident = common::resident(&data);
    let levels = common::levels(&data);
    let (name, main, _st, stream) = levels.iter().find(|l| l.0 == "downtown").unwrap();
    let a = LevelArchives { name, main, stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&resident) };
    let lib = std::sync::Arc::new(Library::build(&a, 'b').unwrap());
    let mut cues: Vec<Cue> = Vec::new();
    for def in 0..lib.defs.len() {
        let mut r = Runner::new(lib.clone());
        r.start(def, &[]);
        for _ in 0..60 * 20 {
            let (ev, _) = r.tick();
            cues.extend(ev.iter().filter_map(|e| ss_sandbox::powerplay::audio_cue(&lib, e)));
        }
        if cues.len() >= 20 {
            break;
        }
    }
    assert!(!cues.is_empty() && cues.iter().all(|c| c.outer > c.inner && c.pos.iter().all(|x| x.is_finite())));
    let mut g = GameAudio::new(44100, SoundSet::stand_ins(44100), Music::default());
    let mut out = vec![0.0f32; 2 * 735];
    let mut peak = 0.0f32;
    for c in cues.iter().take(5) {
        let at = c.pos;
        let f = Feed { cues: vec![*c], listener: ss_audio::spatial::Listener { pos: [at[0] + c.inner * 0.5, at[1], at[2]], right: [1.0, 0.0, 0.0], vel: [0.0; 3] }, ..Feed::default() };
        g.update(&f);
        g.mixer.lock().unwrap().render(&mut out);
        peak = out.iter().fold(peak, |a, x| a.max(x.abs()));
    }
    println!("FIG powerplay_cues.n={} first_inner={} first_outer={} played={:?} peak={peak:.3}", cues.len(), cues[0].inner, cues[0].outer, g.stats.played);
    assert!(g.stats.played.get("powerplay_cue_stand_in").copied().unwrap_or(0) + g.stats.played.get("powerplay_cue").copied().unwrap_or(0) == 5 && peak > 0.01);
}

#[test]
fn every_car_has_its_tonic_bank_and_the_engine_plays_it() {
    use ss_audio_formats::TonicBank;
    let Some(data) = common::game_data() else { return eprintln!("game data absent: skipped") };
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == "downtown").unwrap();
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let db = String::from_utf8_lossy(&ss_sandbox::archives::entry(a.resident, "vehicles/vehicledatabase.xml").unwrap()).into_owned();
    let cars: Vec<&str> = db.split("<Car ID=\"").skip(1).filter_map(|r| r.split('"').next()).collect();
    let mut names = std::collections::BTreeSet::new();
    for car in &cars {
        let name = ss_sandbox::audio::audio_file(&a, car).unwrap_or_else(|| panic!("{car} has no AudioFile"));
        for (split, rate) in [(false, 44100), (true, 21000)] {
            let f = ss_sandbox::audio::tonic_file(&a, car, split).unwrap_or_else(|| panic!("{car}: no bank {name} (split {split})"));
            assert_eq!(TonicBank::parse(&f.bytes).unwrap().sample_rate, rate, "{}", f.path);
        }
        names.insert(name);
    }
    println!("FIG tonic.cars={} audio_files={} (each with .tonic 44100 and .tonic2 21000)", cars.len(), names.len());
    let f = Feeder::new(&a, "musclecar_12");
    assert_eq!(f.tonic.as_ref().map(|t| t.path.as_str()), Some("audio/tonic/_outputfiles/truck_06.tonic"));
    let split = Feeder::with_layout(&a, "musclecar_12", true);
    assert_eq!(split.tonic.as_ref().map(|t| t.path.as_str()), Some("audio/tonic/_outputfiles/truck_06.tonic2"));
    let mut e = f.grain_engine(44100).expect("the bank builds an engine");
    let mut out = vec![0.0f32; 44100];
    e.render(0.5, 1.0, &mut out);
    assert!(out.iter().all(|x| x.is_finite()) && out.iter().any(|x| x.abs() > 0.01));
    let mut g = GameAudio::new(44100, SoundSet::stand_ins(44100), Music::default());
    g.use_grain_engine(f.grain_engine(44100).unwrap(), &f.tonic.as_ref().unwrap().path);
    assert!(g.sounds.report().iter().any(|l| l.contains("Engine: audio/tonic/_outputfiles/truck_06.tonic/granular engine")));
    let mut mix = vec![0.0f32; 2 * 735];
    let mut peak = 0.0f32;
    for k in 0..120 {
        g.update(&Feed { rpm: 1000.0 + 5000.0 * (k as f32 / 120.0), load: 1.0, ..Feed::default() });
        g.mixer.lock().unwrap().render(&mut mix);
        peak = mix.iter().fold(peak, |a, x| a.max(x.abs()));
    }
    println!("FIG tonic.engine_peak={peak:.3}");
    assert!(peak > 0.02 && peak <= 1.0);
}
