//! The engine as the native player wires it (grain source + state engine, rate 48 kHz) from the first tick: no burst at the start, no clipping at idle or under load
//! (skipped without the game folder). Found in the native run of task L25 (docs/42 section 11).
mod common;
use ss_assets::ark::ArkSource;
use ss_audio::game::{GameAudio, SoundSet};
use ss_audio::music::Music;
use ss_driving::car::Controls;
use ss_sandbox::audio::Feeder;
use ss_sandbox::{Archives, Options, Session};

const RATE: u32 = 48000;

#[test]
fn the_state_engine_starts_without_a_burst() {
    let Some(data) = common::game_data() else { return eprintln!("game data absent: skipped") };
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == "downtown").unwrap();
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let o = Options { race: true, ..Options::default() };
    let mut s = Session::new(&a, &o).unwrap();
    let mut feeder = Feeder::new(&a, &o.car);
    let Some(e) = feeder.grain_engine(RATE) else { return eprintln!("no Tonic bank: skipped") };
    let mut g = GameAudio::new(RATE, SoundSet::stand_ins(RATE), Music::default());
    g.use_grain_engine(e, "test");
    g.use_state_engine(feeder.state_engine());
    g.stop_loops();
    let mut out = vec![0.0f32; 2 * (RATE as usize / 60)];
    let (mut peaks, mut idle_rms) = (Vec::new(), Vec::new());
    // the device callback runs before the first update of the director
    for _ in 0..12 {
        g.mixer.lock().unwrap().render(&mut out);
        peaks.push(out.iter().fold(0.0f32, |p, x| p.max(x.abs())));
    }
    for k in 0..60 * 8 {
        let c = Controls { throttle: if k > 60 * 4 { 1.0 } else { 0.0 }, ..Controls::default() };
        s.tick(&c);
        let f = feeder.feed(&s, c.throttle, Vec::new()).unwrap();
        g.update(&f);
        g.mixer.lock().unwrap().render(&mut out);
        peaks.push(out.iter().fold(0.0f32, |p, x| p.max(x.abs())));
        if k < 60 * 4 {
            idle_rms.push((out.iter().map(|x| x * x).sum::<f32>() / out.len() as f32).sqrt());
        }
    }
    let first = peaks[..42].iter().cloned().fold(0.0, f32::max);
    let later = peaks[72..60 * 4].iter().cloned().fold(0.0, f32::max);
    println!("FIG engine_start.peak_first_half_second={first:.3} peak_idle_after={later:.3} peak_all={:.3}", peaks.iter().cloned().fold(0.0, f32::max));
    let (cut, pre) = g.mixer.lock().unwrap().take_clip_stats();
    println!("FIG engine_start.pre_clamp_peak={pre:.3} samples_cut={cut}");
    assert!(first <= 3.0 * later.max(0.05), "the first 0.5 s peaks at {first}, the idle after it at {later}");
    assert!(pre < 1.2 && cut < 100, "the engine alone clips: pre-clamp peak {pre}, {cut} samples cut");
}
